#[derive(Clone, Copy)]
struct State {
    first: i64,
    second: i64,
    code: i64,
    wild: i64,
}

struct Fragment {
    start: i64,
    finish: i64,
}

struct Parser<'a> {
    pattern: &'a [u8],
    pos: usize,
    states: Vec<State>,
}

impl<'a> Parser<'a> {
    fn allocate_plain(&mut self) -> i64 {
        let id = self.states.len() as i64;
        self.states.push(State {
            first: -1,
            second: -1,
            code: -1,
            wild: 0,
        });
        id
    }

    fn make_char(&mut self, code: i64, wild: i64) -> Fragment {
        let source = self.allocate_plain();
        let target = self.allocate_plain();
        let offset = source as usize;
        self.states[offset].first = target;
        self.states[offset].code = code;
        self.states[offset].wild = wild;
        Fragment {
            start: source,
            finish: target,
        }
    }

    fn make_empty(&mut self) -> Fragment {
        let state = self.allocate_plain();
        Fragment {
            start: state,
            finish: state,
        }
    }

    fn concat(&mut self, left: Fragment, right: Fragment) -> Fragment {
        self.states[left.finish as usize].first = right.start;
        Fragment {
            start: left.start,
            finish: right.finish,
        }
    }

    fn alternate(&mut self, left: Fragment, right: Fragment) -> Fragment {
        let start = self.allocate_plain();
        let finish = self.allocate_plain();
        let s = start as usize;
        self.states[s].first = left.start;
        self.states[s].second = right.start;
        self.states[left.finish as usize].first = finish;
        self.states[right.finish as usize].first = finish;
        Fragment { start, finish }
    }

    fn star(&mut self, inner: Fragment) -> Fragment {
        let start = self.allocate_plain();
        let finish = self.allocate_plain();
        let s = start as usize;
        self.states[s].first = inner.start;
        self.states[s].second = finish;
        let f = inner.finish as usize;
        self.states[f].first = inner.start;
        self.states[f].second = finish;
        Fragment { start, finish }
    }

    fn parse_atom(&mut self) -> Fragment {
        let code = self.pattern[self.pos] as i64;
        if code == 40 {
            self.pos += 1;
            let inner = self.parse_alternation();
            if self.pos < self.pattern.len() && self.pattern[self.pos] as i64 == 41 {
                self.pos += 1;
            }
            return inner;
        }
        self.pos += 1;
        if code == 46 {
            return self.make_char(0, 1);
        }
        self.make_char(code & 255, 0)
    }

    fn parse_sequence(&mut self) -> Fragment {
        let mut result = self.make_empty();
        while self.pos < self.pattern.len() {
            let code = self.pattern[self.pos] as i64;
            if code == 41 || code == 124 {
                break;
            }
            let mut atom = self.parse_atom();
            while self.pos < self.pattern.len() && self.pattern[self.pos] as i64 == 42 {
                self.pos += 1;
                atom = self.star(atom);
            }
            result = self.concat(result, atom);
        }
        result
    }

    fn parse_alternation(&mut self) -> Fragment {
        let mut result = self.parse_sequence();
        while self.pos < self.pattern.len() {
            if self.pattern[self.pos] as i64 != 124 {
                break;
            }
            self.pos += 1;
            let right = self.parse_sequence();
            result = self.alternate(result, right);
        }
        result
    }
}

fn epsilon_closure(states: &[State], mask: i64) -> i64 {
    let mut current = mask;
    let mut changed: i64 = 1;
    while changed != 0 {
        changed = 0;
        let mut index = 0;
        while index < states.len() {
            if ((current >> index) & 1) != 0 {
                let state = states[index];
                if state.code < 0 {
                    let first = state.first;
                    let second = state.second;
                    if first >= 0 && ((current >> first) & 1) == 0 {
                        current |= 1 << first;
                        changed = 1;
                    }
                    if second >= 0 && ((current >> second) & 1) == 0 {
                        current |= 1 << second;
                        changed = 1;
                    }
                }
            }
            index += 1;
        }
    }
    current
}

fn move_set(states: &[State], mask: i64, byte: i64) -> i64 {
    let mut moved: i64 = 0;
    let mut index = 0;
    while index < states.len() {
        if ((mask >> index) & 1) != 0 {
            let state = states[index];
            if state.code >= 0 && (state.code == byte || state.wild != 0) {
                moved |= 1 << state.first;
            }
        }
        index += 1;
    }
    moved
}

fn build_dfa(states: &[State], start: i64, accept: i64) -> (Vec<i64>, Vec<i64>) {
    let capacity = 1024usize;
    let mut subsets = vec![0_i64; capacity];
    let mut trans = vec![0_i64; capacity * 256];
    let mut flags = vec![0_i64; capacity];
    let initial = epsilon_closure(states, 1 << start);
    let mut count = 1_usize;
    if initial != 0 {
        subsets[1] = initial;
        count = 2;
    }
    let mut queue = 1_usize;
    while queue < count {
        let mut byte = 0_usize;
        while byte < 256 {
            let moved = move_set(states, subsets[queue], byte as i64);
            let closed = epsilon_closure(states, moved);
            let mut target = 0_usize;
            if closed != 0 {
                let mut found = 1_usize;
                while found < count {
                    if subsets[found] == closed {
                        target = found;
                        break;
                    }
                    found += 1;
                }
                if target == 0 && count < capacity {
                    target = count;
                    subsets[count] = closed;
                    count += 1;
                }
            }
            trans[queue * 256 + byte] = target as i64;
            byte += 1;
        }
        queue += 1;
    }
    let mut index = 0_usize;
    while index < count {
        if index > 0 && ((subsets[index] >> accept) & 1) != 0 {
            flags[index] = 1;
        }
        index += 1;
    }
    trans.truncate(count * 256);
    flags.truncate(count);
    (trans, flags)
}

fn fill_input(buffer: &mut [u8]) {
    let mut rng: i64 = 424_242;
    let mut index = 0_usize;
    while index < buffer.len() {
        rng = rng.wrapping_mul(1_103_515_245).wrapping_add(12_345) & 2_147_483_647;
        let pick = (rng >> 16) & 7;
        let mut code: i64 = 97;
        if pick >= 6 {
            code = 99 + (pick & 1);
        } else if pick >= 3 {
            code = 98;
        }
        buffer[index] = code as u8;
        index += 1;
    }
}

fn scan_input(buffer: &[u8], trans: &[i64], flags: &[i64], start_state: i64) -> i64 {
    let mut state = start_state;
    let mut matches: i64 = 0;
    let mut rolling: i64 = 0;
    for &byte in buffer {
        let next = trans[state as usize * 256 + byte as usize];
        rolling = rolling.wrapping_mul(131).wrapping_add(next) & 0xffff_ffff;
        if flags[next as usize] != 0 {
            matches += 1;
            state = start_state;
        } else {
            state = next;
        }
    }
    matches.wrapping_mul(7919).wrapping_add(rolling) & 0xffff_ffff
}

fn main() {
    let pattern = b"(a|b)*a(a|b)(a|b)b(a|b)*";
    let mut parser = Parser {
        pattern,
        pos: 0,
        states: Vec::new(),
    };
    let parsed = parser.parse_alternation();
    let wild = parser.make_char(0, 1);
    let prefix = parser.star(wild);
    let full = parser.concat(prefix, parsed);
    let nfa_states = parser.states.len() as i64;
    let (trans, flags) = build_dfa(&parser.states, full.start, full.finish);
    let dfa_states = flags.len() as i64;
    let mut buffer = vec![0_u8; 8_388_608];
    fill_input(&mut buffer);
    let scan = scan_input(&buffer, &trans, &flags, 1);
    let checksum = scan
        .wrapping_add(nfa_states * 131)
        .wrapping_add(dfa_states * 17)
        & 0xffff_ffff;
    println!("{}", checksum);
}
