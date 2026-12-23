#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Topology {
    pub processors: usize,
    pub nodes: Vec<usize>,
}

impl Topology {
    pub fn single(processors: usize) -> Self {
        let processors = processors.max(1);
        Self {
            processors,
            nodes: vec![processors],
        }
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len().max(1)
    }

    pub fn processors_on(&self, node: usize) -> usize {
        self.nodes.get(node).copied().unwrap_or(1).max(1)
    }
}

pub fn detect_topology() -> Topology {
    let available = std::thread::available_parallelism().map_or(1, |value| value.get());
    let nodes = platform_nodes().filter(|nodes| !nodes.is_empty());
    nodes.map_or_else(
        || Topology::single(available),
        |nodes| {
            let total: usize = nodes.iter().sum::<usize>().max(1);
            Topology {
                processors: total.max(available),
                nodes,
            }
        },
    )
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    #[link_name = "GetNumaHighestNodeNumber"]
    fn raw_highest_node(number: *mut u32) -> i32;
    #[link_name = "GetNumaNodeProcessorMask"]
    fn raw_node_mask(node: u16, mask: *mut u64) -> i32;
}

#[cfg(windows)]
fn platform_nodes() -> Option<Vec<usize>> {
    let mut highest = 0_u32;
    let ok = unsafe { raw_highest_node(&raw mut highest) };
    if ok == 0 || highest >= 64 {
        return None;
    }
    let mut nodes = Vec::new();
    for node in 0..=highest {
        let Ok(index) = u16::try_from(node) else {
            continue;
        };
        let mut mask = 0_u64;
        let ok = unsafe { raw_node_mask(index, &raw mut mask) };
        if ok != 0 && mask != 0 {
            let count = usize::try_from(mask.count_ones()).ok()?;
            nodes.push(count);
        }
    }
    (!nodes.is_empty()).then_some(nodes)
}

#[cfg(target_os = "linux")]
fn platform_nodes() -> Option<Vec<usize>> {
    let online = std::fs::read_to_string("/sys/devices/system/node/online").ok()?;
    let ids = parse_ranges(online.trim())?;
    let mut nodes = Vec::new();
    for id in ids {
        let path = format!("/sys/devices/system/node/node{id}/cpulist");
        let list = std::fs::read_to_string(path).ok()?;
        let cpus = parse_ranges(list.trim())?;
        let count = cpus.len();
        if count > 0 {
            nodes.push(count);
        }
    }
    (!nodes.is_empty()).then_some(nodes)
}

#[cfg(target_os = "linux")]
fn parse_ranges(text: &str) -> Option<Vec<usize>> {
    let mut values = Vec::new();
    for part in text.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if let Some((start, end)) = part.split_once('-') {
            let start: usize = start.parse().ok()?;
            let end: usize = end.parse().ok()?;
            if end < start || end.saturating_sub(start) > 4096 {
                return None;
            }
            values.extend(start..=end);
        } else {
            values.push(part.parse().ok()?);
        }
    }
    Some(values)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn platform_nodes() -> Option<Vec<usize>> {
    None
}

#[cfg(test)]
mod tests {
    use super::{Topology, detect_topology};

    #[test]
    fn topology_reports_positive_processors_per_node() {
        let topology = detect_topology();
        assert!(topology.processors >= 1);
        assert!(topology.node_count() >= 1);
        assert!(topology.processors >= topology.nodes.iter().sum::<usize>());
        assert!(topology.nodes.iter().all(|count| *count >= 1));
        assert!(topology.node_count() >= 1);
        assert!(topology.processors_on(0) >= 1);
        assert!(topology.processors_on(usize::MAX) >= 1);
    }

    #[test]
    fn single_topology_has_one_full_node() {
        let topology = Topology::single(7);
        assert_eq!(topology.processors, 7);
        assert_eq!(topology.nodes, vec![7]);
        assert_eq!(Topology::single(0).processors, 1);
    }
}
