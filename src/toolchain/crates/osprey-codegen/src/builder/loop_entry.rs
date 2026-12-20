//! The loops being emitted in the current function, and what is known on entry to one.
use super::Codegen;

impl Codegen {
    /// Note that the loop headed by block `header`, whose entry branch is already
    /// emitted, is open until [`leave_loop`](Self::leave_loop).
    pub(crate) fn enter_loop(&mut self, header: &str) {
        self.open_loops.push(header.to_owned());
    }

    pub(crate) fn leave_loop(&mut self) {
        drop(self.open_loops.pop());
    }

    pub(crate) fn in_open_loop(&self) -> bool {
        !self.open_loops.is_empty()
    }

    pub(crate) fn current_loop_header(&self) -> Option<String> {
        self.open_loops.last().cloned()
    }

    /// The line of the branch that enters the loop headed by `header`: the first
    /// one, since every back edge is emitted inside the loop.
    fn loop_entry_line(&self, header: &str) -> Option<usize> {
        let branch = format!("  br label %{header}");
        self.cur_lines.iter().position(|line| {
            line.strip_prefix(&branch)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(','))
        })
    }

    /// The header of the outermost open loop that `operand`, a parameter or a
    /// register, is defined before: one value for as long as that loop runs.
    pub(crate) fn loop_after_definition(&self, operand: &str) -> Option<String> {
        let defined = if operand.starts_with("%$p") {
            0
        } else {
            let definition = format!("  {operand} = ");
            self.cur_lines
                .iter()
                .position(|line| line.starts_with(&definition))?
        };
        self.open_loops
            .iter()
            .find(|header| self.loop_entry_line(header) > Some(defined))
            .cloned()
    }

    /// Emit `line` just before the loop headed by `header` is entered.
    pub(crate) fn emit_on_loop_entry(&mut self, header: &str, line: &str) {
        if let Some(at) = self.loop_entry_line(header) {
            self.cur_lines.insert(at, format!("  {line}"));
        }
    }
}
