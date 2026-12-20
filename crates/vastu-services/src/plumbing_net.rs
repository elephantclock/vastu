//! Rooted view of a service network for sizing and checks (plumbing and drainage share it).

use crate::checks::{length, polyline};
use std::collections::BTreeMap;
use vastu_bim::{NodeKind, P3, System};

/// A system's nodes and segments with parent links. Segments run from the source side to the
/// terminal side, so a segment's `to` node is the child.
pub(crate) struct Net<'a> {
    pub system: &'a System,
    pub index: BTreeMap<&'a str, usize>,
    /// Segment that arrives at each node (`None` for roots).
    pub parent_seg: Vec<Option<usize>>,
    /// Segments leaving each node.
    pub children: Vec<Vec<usize>>,
    /// Polyline length of each segment, metres.
    pub len: Vec<f64>,
}

impl<'a> Net<'a> {
    pub fn new(system: &'a System) -> Self {
        let index: BTreeMap<&str, usize> = system
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.id.as_str(), i))
            .collect();
        let mut parent_seg = vec![None; system.nodes.len()];
        let mut children = vec![Vec::new(); system.nodes.len()];
        let mut len = Vec::new();
        // Segments that close a loop or give a node a second parent are left out of the
        // tree (the generic checks report them), so the walks below always end.
        let mut set: Vec<usize> = (0..system.nodes.len()).collect();
        fn find(set: &mut [usize], mut x: usize) -> usize {
            while set[x] != x {
                set[x] = set[set[x]];
                x = set[x];
            }
            x
        }
        for (k, g) in system.segments.iter().enumerate() {
            len.push(polyline(system, g).map_or(0.0, |p| length(&p)));
            if let (Some(&a), Some(&b)) = (index.get(g.from.as_str()), index.get(g.to.as_str())) {
                let (ra, rb) = (find(&mut set, a), find(&mut set, b));
                if ra != rb && parent_seg[b].is_none() {
                    set[ra] = rb;
                    children[a].push(k);
                    parent_seg[b] = Some(k);
                }
            }
        }
        Self {
            system,
            index,
            parent_seg,
            children,
            len,
        }
    }

    /// Node index at the `from` end of segment `k`.
    pub fn from(&self, k: usize) -> usize {
        self.index[self.system.segments[k].from.as_str()]
    }

    /// Node index at the `to` end of segment `k`.
    pub fn to(&self, k: usize) -> usize {
        self.index[self.system.segments[k].to.as_str()]
    }

    /// Terminal element ids at or below node `n`.
    pub fn terminals_below(&self, n: usize, out: &mut Vec<&'a str>) {
        if let NodeKind::Terminal { element } = &self.system.nodes[n].kind {
            out.push(element.as_str());
        }
        for &k in &self.children[n] {
            self.terminals_below(self.to(k), out);
        }
    }

    /// Terminal elements below each segment (its `to` node included), by segment.
    pub fn below(&self) -> Vec<Vec<&'a str>> {
        (0..self.system.segments.len())
            .map(|k| {
                let mut v = Vec::new();
                self.terminals_below(self.to(k), &mut v);
                v
            })
            .collect()
    }

    /// Segments on the path from the root down to node `n`, root first.
    pub fn path(&self, mut n: usize) -> Vec<usize> {
        let mut p = Vec::new();
        while let Some(k) = self.parent_seg[n] {
            p.push(k);
            n = self.from(k);
        }
        p.reverse();
        p
    }

    /// Root (source) node of node `n`.
    pub fn root(&self, mut n: usize) -> usize {
        while let Some(k) = self.parent_seg[n] {
            n = self.from(k);
        }
        n
    }

    pub fn pos(&self, n: usize) -> P3 {
        self.system.nodes[n].position
    }
}
