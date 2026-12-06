//! The shape of a function's control flow: reverse postorder, dominators,
//! merge blocks and loop headers. The emitter turns it into `block`, `loop`
//! and `if` with no dispatch loop [WASM-TARGET-DIRECT-FLOW], after Ramsey,
//! "Beyond Relooper" (ICFP 2022).

use crate::ir::Function;
use std::collections::HashMap;

pub(crate) struct Flow {
    /// Each block's reverse-postorder number; `None` when nothing reaches it.
    number: Vec<Option<usize>>,
    /// Each block's immediate dominator.
    dominator: Vec<usize>,
    /// Forward edges into each block, counted once per edge.
    forward: Vec<usize>,
    loops: Vec<bool>,
    /// Dominator-tree children that are merge blocks, latest first.
    merges: Vec<Vec<usize>>,
    successors: Vec<Vec<usize>>,
}

/// The entry at `index`, or the type's zero past the end.
fn at<T: Copy + Default>(list: &[T], index: usize) -> T {
    list.get(index).copied().unwrap_or_default()
}

fn put<T>(list: &mut [T], index: usize, value: T) {
    if let Some(slot) = list.get_mut(index) {
        *slot = value;
    }
}

fn row(lists: &[Vec<usize>], index: usize) -> &[usize] {
    lists.get(index).map_or(&[], Vec::as_slice)
}

fn successors(function: &Function) -> Result<Vec<Vec<usize>>, String> {
    let index: HashMap<&str, usize> = function
        .blocks
        .iter()
        .enumerate()
        .map(|(at, block)| (block.label.as_str(), at))
        .collect();
    function
        .blocks
        .iter()
        .map(|block| {
            let targets = block.successors().into_iter();
            targets
                .map(|to| {
                    index
                        .get(to)
                        .copied()
                        .ok_or_else(|| format!("no block `{to}`"))
                })
                .collect()
        })
        .collect()
}

/// Blocks in postorder from the entry, without recursion.
fn postorder(successors: &[Vec<usize>]) -> Vec<usize> {
    let mut seen = vec![false; successors.len()];
    let mut order = Vec::new();
    let mut stack = vec![(0_usize, 0_usize)];
    put(&mut seen, 0, true);
    while let Some((block, next)) = stack.pop() {
        match row(successors, block).get(next) {
            Some(&to) => {
                stack.push((block, next + 1));
                if !at(&seen, to) {
                    put(&mut seen, to, true);
                    stack.push((to, 0));
                }
            }
            None => order.push(block),
        }
    }
    order
}

impl Flow {
    pub(crate) fn new(function: &Function) -> Result<Self, String> {
        let successors = successors(function)?;
        let mut order = postorder(&successors);
        order.reverse();
        let count = successors.len();
        let mut number = vec![None; count];
        for (at, block) in order.iter().enumerate() {
            put(&mut number, *block, Some(at));
        }
        let mut flow = Self {
            number,
            dominator: vec![0; count],
            forward: vec![0; count],
            loops: vec![false; count],
            merges: vec![Vec::new(); count],
            successors,
        };
        flow.dominators(&order);
        flow.classify(&order, &function.name)?;
        Ok(flow)
    }

    fn predecessors(&self, order: &[usize]) -> Vec<Vec<usize>> {
        let mut into = vec![Vec::new(); self.successors.len()];
        for &from in order {
            for &to in row(&self.successors, from) {
                if let Some(sources) = into.get_mut(to) {
                    sources.push(from);
                }
            }
        }
        into
    }

    /// Cooper, Harvey and Kennedy's iteration over reverse postorder.
    fn dominators(&mut self, order: &[usize]) {
        let into = self.predecessors(order);
        let mut known = vec![false; self.successors.len()];
        put(&mut known, 0, true);
        let mut changed = true;
        while changed {
            changed = false;
            for &block in order.iter().skip(1) {
                let mut ready = row(&into, block)
                    .iter()
                    .copied()
                    .filter(|from| at(&known, *from));
                let Some(first) = ready.next() else { continue };
                let found = ready.fold(first, |a, b| self.meet(a, b));
                changed |= !at(&known, block) || at(&self.dominator, block) != found;
                put(&mut known, block, true);
                put(&mut self.dominator, block, found);
            }
        }
    }

    fn meet(&self, mut a: usize, mut b: usize) -> usize {
        while a != b {
            while at(&self.number, a) > at(&self.number, b) {
                a = at(&self.dominator, a);
            }
            while at(&self.number, b) > at(&self.number, a) {
                b = at(&self.dominator, b);
            }
        }
        a
    }

    fn dominates(&self, above: usize, mut block: usize) -> bool {
        while block != above && block != 0 {
            block = at(&self.dominator, block);
        }
        block == above
    }

    /// Count forward edges, mark loop headers, and hang each merge block
    /// under its dominator.
    fn classify(&mut self, order: &[usize], name: &str) -> Result<(), String> {
        for &from in order {
            for to in row(&self.successors, from).to_vec() {
                if !self.is_back(from, to) {
                    let count = at(&self.forward, to) + 1;
                    put(&mut self.forward, to, count);
                } else if self.dominates(to, from) {
                    put(&mut self.loops, to, true);
                } else {
                    return Err(format!(
                        "`{name}` has a loop with two entries, which has no structured form"
                    ));
                }
            }
        }
        for &block in order.iter().skip(1).rev() {
            let above = at(&self.dominator, block);
            if let (true, Some(merges)) = (self.is_merge(block), self.merges.get_mut(above)) {
                merges.push(block);
            }
        }
        Ok(())
    }

    /// The edge goes backwards in reverse postorder.
    pub(crate) fn is_back(&self, from: usize, to: usize) -> bool {
        at(&self.number, to) <= at(&self.number, from)
    }

    pub(crate) fn is_merge(&self, block: usize) -> bool {
        at(&self.forward, block) > 1
    }

    pub(crate) fn is_loop(&self, block: usize) -> bool {
        at(&self.loops, block)
    }

    pub(crate) fn merges(&self, block: usize) -> &[usize] {
        row(&self.merges, block)
    }
}
