//! [CORRECT-BY-CONSTRUCTION] [MATH-CODE-TREE] Which modifiers an effect operation may be declared with is generated from
//! `src/modifier_rules.lean`, the definition that its theorem is about. `src/signature.rs` runs it.

fn main() -> Result<(), String> {
    let style = osprey_lean::TreeStyle {
        names: &[],
        public: &[],
        imports: &[],
    };
    osprey_lean::build_trees("src/modifier_rules.lean", style)
}
