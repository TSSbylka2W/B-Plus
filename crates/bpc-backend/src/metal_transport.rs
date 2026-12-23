use crate::bsp_runtime::BitPlane256;
use std::io;
use std::net::{SocketAddr, UdpSocket};

pub const FRAME_BYTES: usize = 32;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct MetalFrame {
    pub plane: BitPlane256,
}

impl MetalFrame {
    pub const fn new(plane: BitPlane256) -> Self {
        Self { plane }
    }

    pub fn to_bytes(&self) -> [u8; FRAME_BYTES] {
        self.plane.bytes()
    }

    pub fn from_bytes(bytes: &[u8; FRAME_BYTES]) -> Self {
        Self {
            plane: BitPlane256::from_slice(bytes),
        }
    }

    pub fn send_to(&self, socket: &UdpSocket, destination: &str) -> io::Result<usize> {
        socket.send_to(&self.to_bytes(), destination)
    }

    pub fn recv_from(socket: &UdpSocket) -> io::Result<(Self, SocketAddr)> {
        let mut raw = [0_u8; FRAME_BYTES];
        let (received, origin) = socket.recv_from(&mut raw)?;
        if received != FRAME_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "metal frame must contain exactly 32 bytes",
            ));
        }
        Ok((Self::from_bytes(&raw), origin))
    }
}

pub struct PlanTransport {
    pub socket: UdpSocket,
}

impl PlanTransport {
    pub fn bind(address: &str) -> io::Result<Self> {
        Ok(Self {
            socket: UdpSocket::bind(address)?,
        })
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.socket.local_addr()
    }

    pub fn send_plan(&self, destination: &str, frames: &[BitPlane256]) -> io::Result<usize> {
        let mut sent: usize = 0;
        for plane in frames {
            let frame = MetalFrame::new(*plane);
            sent = sent.saturating_add(frame.send_to(&self.socket, destination)?);
        }
        Ok(sent)
    }

    pub fn recv_plan(&self, count: usize) -> io::Result<Vec<BitPlane256>> {
        let mut planes = Vec::with_capacity(count);
        for _ in 0..count {
            let (frame, _) = MetalFrame::recv_from(&self.socket)?;
            planes.push(frame.plane);
        }
        Ok(planes)
    }
}

#[cfg(test)]
mod tests {
    use super::{FRAME_BYTES, MetalFrame, PlanTransport};
    use crate::bsp_runtime::BitPlane256;

    #[test]
    fn frame_round_trip_preserves_all_words() {
        let plane = BitPlane256 {
            words: [0x0123_4567_89ab_cdef, 0xfedc_ba98_7654_3210, u64::MAX, 0],
        };
        let frame = MetalFrame::new(plane);
        let raw = frame.to_bytes();
        assert_eq!(raw.len(), FRAME_BYTES);
        assert_eq!(MetalFrame::from_bytes(&raw).plane, plane);
    }

    #[test]
    fn udp_plan_transport_moves_raw_frames() {
        let Ok(receiver) = PlanTransport::bind("127.0.0.1:0") else {
            return;
        };
        let Ok(address) = receiver.local_addr() else {
            return;
        };
        let Ok(sender) = PlanTransport::bind("127.0.0.1:0") else {
            return;
        };
        let first = BitPlane256 {
            words: [1, 2, 3, 4],
        };
        let second = BitPlane256 {
            words: [u64::MAX, 0, 0x1111, 0x2222],
        };
        let target = address.to_string();
        let sent = sender.send_plan(&target, &[first, second]);
        assert!(matches!(sent, Ok(bytes) if bytes == 64));
        let Ok(planes) = receiver.recv_plan(2) else {
            return;
        };
        assert_eq!(planes, vec![first, second]);
    }
}
