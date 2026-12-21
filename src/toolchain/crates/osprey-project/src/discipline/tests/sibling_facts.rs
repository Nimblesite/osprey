//! Same-namespace modules checked by the same discipline keep their own
//! checked annotations when a later sibling's `facts` arrive via
//! `every_caller`, while `hm` callers still run in `caller` mode
//! ([TYPES-DISCIPLINE-FACTS]).

use super::*;
use std::cell::RefCell;
use std::collections::VecDeque;

struct Replay {
    replies: RefCell<VecDeque<String>>,
    requests: RefCell<Vec<serde_json::Value>>,
}

impl CheckerRunner for Replay {
    fn run(&self, _: &Discipline, request: &str) -> Result<String, String> {
        let parsed: serde_json::Value =
            serde_json::from_str(request).map_err(|error| error.to_string())?;
        self.requests.borrow_mut().push(parsed);
        self.replies
            .borrow_mut()
            .pop_front()
            .ok_or_else(|| String::from("no scripted reply"))
    }

    fn binary_digest(&self, _: &Discipline) -> Result<u64, String> {
        Ok(0)
    }
}

fn reply_with_facts(signature: &str, erased: &str, module: &str, facts: &str) -> String {
    serde_json::json!({
        "version": VERSION,
        "result": "accepted",
        "signature": signature,
        "erased": { "flavor": "ml", "source": erased },
        "facts": { module: facts },
        "diagnostics": []
    })
    .to_string()
}

#[test]
fn same_discipline_sibling_rechecks_in_module_mode_while_hm_caller_uses_caller_mode() {
    let consumer_src = "// osprey: types=bounded\nnamespace synth\n\nmodule Caller\n    export call p = Callee::scale p\n";
    let provider_src =
        "// osprey: types=bounded\nnamespace synth\n\nmodule Callee\n    export scale p = p\n";
    let plain_src = "namespace synth\n\nmodule Plain\n    export run () = Callee::scale 50\n";
    let consumer_erased = consumer_src.replace("types=bounded", "types=hm");
    let provider_erased = provider_src.replace("types=bounded", "types=hm");
    let consumer_sig = "signature Caller\n    call : (int) -> int\n";
    let provider_sig = "signature Callee\n    scale : (int) -> int\n";
    let provider_facts =
        "[{\"name\":\"scale\",\"params\":[\"p\"],\"bounds\":[{\"param\":\"p\",\"lo\":0,\"hi\":100}]}]";

    let config = temp_project("same-discipline-sibling");
    let registry = registry(&config.directory);
    let runner = Replay {
        replies: RefCell::new(VecDeque::from([
            accepted(consumer_sig, &consumer_erased),
            reply_with_facts(provider_sig, &provider_erased, "Callee", provider_facts),
            accepted(consumer_sig, &consumer_erased),
            accepted("", ""),
        ])),
        requests: RefCell::new(Vec::new()),
    };
    let sources = vec![
        source_at("src/Caller.ospml", consumer_src),
        source_at("src/Callee.ospml", provider_src),
        source_at("src/Plain.ospml", plain_src),
    ];

    let checked = apply_with(&config, sources, &runner, &registry).expect("all modules accepted");
    assert_eq!(checked.len(), 3);

    let requests = runner.requests.borrow();
    assert_eq!(
        requests.len(),
        4,
        "Caller + Callee + Caller recheck + Plain caller"
    );
    let consumer_recheck = &requests[2];
    assert_eq!(consumer_recheck["module"]["path"], "src/Caller.ospml");
    assert_eq!(
        consumer_recheck["mode"], "module",
        "same-discipline sibling keeps module mode so its own verified bounds remain active"
    );
    assert_eq!(consumer_recheck["imports"][0]["name"], "synth::Callee");
    assert_eq!(consumer_recheck["imports"][0]["facts"], provider_facts);

    let plain_check = &requests[3];
    assert_eq!(plain_check["module"]["path"], "src/Plain.ospml");
    assert_eq!(
        plain_check["mode"], "caller",
        "plain hm sibling still runs in caller mode"
    );
    assert_eq!(plain_check["imports"][0]["name"], "synth::Callee");

    drop(std::fs::remove_dir_all(&config.directory));
}
