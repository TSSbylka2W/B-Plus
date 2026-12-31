use crate::sft_decoder::{EMBED_DIM, HIDDEN_DIM, SftDecoder, TOTAL_INPUT};

pub struct Buffers {
    pub input: Vec<f32>,
    pub hidden: Vec<f32>,
    pub logits: Vec<f32>,
    pub probs: Vec<f32>,
    pub dlogits: Vec<f32>,
    pub dh: Vec<f32>,
    pub dz: Vec<f32>,
    pub embed_grad: Vec<f32>,
}

impl Buffers {
    pub fn new(vocab: usize) -> Self {
        Self {
            input: vec![0.0; TOTAL_INPUT],
            hidden: vec![0.0; HIDDEN_DIM],
            logits: vec![0.0; vocab],
            probs: vec![0.0; vocab],
            dlogits: vec![0.0; vocab],
            dh: vec![0.0; HIDDEN_DIM],
            dz: vec![0.0; HIDDEN_DIM],
            embed_grad: vec![0.0; EMBED_DIM],
        }
    }
}

pub struct Optimizer {
    m_w1: Vec<f32>,
    v_w1: Vec<f32>,
    m_b1: Vec<f32>,
    v_b1: Vec<f32>,
    m_w2: Vec<f32>,
    v_w2: Vec<f32>,
    m_b2: Vec<f32>,
    v_b2: Vec<f32>,
    m_emb: Vec<f32>,
    v_emb: Vec<f32>,
    lr: f32,
    step: u32,
}

fn adam(param: &mut f32, m: &mut f32, v: &mut f32, grad: f32, lr: f32, bc1: f32, bc2: f32) {
    *m = (*m).mul_add(0.9, 0.1 * grad);
    *v = (*v).mul_add(0.999, 0.001 * grad * grad);
    *param -= lr * (*m * bc1) / ((*v * bc2).sqrt() + 1.0e-8);
}

impl Optimizer {
    pub fn new(decoder: &SftDecoder) -> Self {
        Self {
            m_w1: vec![0.0; decoder.w1.len()],
            v_w1: vec![0.0; decoder.w1.len()],
            m_b1: vec![0.0; decoder.b1.len()],
            v_b1: vec![0.0; decoder.b1.len()],
            m_w2: vec![0.0; decoder.w2.len()],
            v_w2: vec![0.0; decoder.w2.len()],
            m_b2: vec![0.0; decoder.b2.len()],
            v_b2: vec![0.0; decoder.b2.len()],
            m_emb: vec![0.0; decoder.embed.len()],
            v_emb: vec![0.0; decoder.embed.len()],
            lr: 0.01,
            step: 0,
        }
    }

    fn correction(&mut self) -> (f32, f32) {
        self.step = self.step.saturating_add(1);
        let t = self.step.min(30);
        let pow1 = 0.9_f32.powi(i32::try_from(t).unwrap_or(30));
        let pow2 = 0.999_f32.powi(i32::try_from(t).unwrap_or(30));
        (1.0 / (1.0 - pow1), 1.0 / (1.0 - pow2))
    }

    pub fn update(
        &mut self,
        decoder: &mut SftDecoder,
        prev: usize,
        target: usize,
        buffers: &mut Buffers,
    ) {
        let vocab = decoder.vocab_len();
        let lr = self.lr;
        let (bc1, bc2) = self.correction();
        for (index, value) in buffers.probs.iter().enumerate() {
            buffers.dlogits[index] = *value - if index == target { 1.0 } else { 0.0 };
        }
        for (h, dz_slot) in buffers.dz.iter_mut().enumerate().take(HIDDEN_DIM) {
            let mut sum = 0.0_f32;
            for (v, value) in buffers.dlogits.iter().enumerate().take(vocab) {
                let weight = decoder.w2.get(h * vocab + v).copied().unwrap_or(0.0);
                sum = weight.mul_add(*value, sum);
            }
            if let Some(dh_slot) = buffers.dh.get_mut(h) {
                *dh_slot = sum;
            }
            let hidden = buffers.hidden.get(h).copied().unwrap_or(0.0);
            *dz_slot = sum * hidden.mul_add(-hidden, 1.0);
        }
        for v in 0..vocab {
            let value = buffers.dlogits.get(v).copied().unwrap_or(0.0);
            adam(
                &mut decoder.b2[v],
                &mut self.m_b2[v],
                &mut self.v_b2[v],
                value,
                lr,
                bc1,
                bc2,
            );
        }
        for h in 0..HIDDEN_DIM {
            let hidden = buffers.hidden.get(h).copied().unwrap_or(0.0);
            for v in 0..vocab {
                let index = h * vocab + v;
                let value = buffers.dlogits.get(v).copied().unwrap_or(0.0);
                let grad = hidden * value;
                adam(
                    &mut decoder.w2[index],
                    &mut self.m_w2[index],
                    &mut self.v_w2[index],
                    grad,
                    lr,
                    bc1,
                    bc2,
                );
            }
        }
        for (e, grad_slot) in buffers.embed_grad.iter_mut().enumerate().take(EMBED_DIM) {
            let mut sum = 0.0_f32;
            let feature = crate::sft_decoder::INPUT_DIM + e;
            for (h, dz) in buffers.dz.iter().enumerate().take(HIDDEN_DIM) {
                let weight = decoder
                    .w1
                    .get(feature * HIDDEN_DIM + h)
                    .copied()
                    .unwrap_or(0.0);
                sum = weight.mul_add(*dz, sum);
            }
            *grad_slot = sum;
        }
        for i in 0..TOTAL_INPUT {
            let input = buffers.input.get(i).copied().unwrap_or(0.0);
            for (h, dz) in buffers.dz.iter().enumerate().take(HIDDEN_DIM) {
                let index = i * HIDDEN_DIM + h;
                let grad = input * *dz;
                adam(
                    &mut decoder.w1[index],
                    &mut self.m_w1[index],
                    &mut self.v_w1[index],
                    grad,
                    lr,
                    bc1,
                    bc2,
                );
            }
        }
        for (h, dz) in buffers.dz.iter().enumerate().take(HIDDEN_DIM) {
            adam(
                &mut decoder.b1[h],
                &mut self.m_b1[h],
                &mut self.v_b1[h],
                *dz,
                lr,
                bc1,
                bc2,
            );
        }
        for (e, grad) in buffers.embed_grad.iter().enumerate().take(EMBED_DIM) {
            let index = prev * EMBED_DIM + e;
            adam(
                &mut decoder.embed[index],
                &mut self.m_emb[index],
                &mut self.v_emb[index],
                *grad,
                lr,
                bc1,
                bc2,
            );
        }
    }
}
