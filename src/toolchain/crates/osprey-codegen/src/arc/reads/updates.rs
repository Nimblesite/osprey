//! The reads of a record update [MEM-REUSE-WHEN].
use super::Reads;
use osprey_ast::FieldAssignment;

impl Reads<'_> {
    /// An updated copy reads each new field, then its base once: where blocks
    /// are reused, a read of the base inside a new field comes before the
    /// update takes it and is no second read.
    pub(super) fn update(&mut self, record: &str, fields: &[FieldAssignment]) {
        let reuses = self.cg.is_some_and(super::super::reuses);
        self.updating.extend(reuses.then(|| record.to_owned()));
        self.visit_all(fields.iter().map(|field| &field.value));
        self.updating
            .truncate(self.updating.len() - usize::from(reuses));
        self.add(record, 1);
    }
}
