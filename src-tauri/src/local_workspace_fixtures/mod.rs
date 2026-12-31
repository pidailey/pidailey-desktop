#![cfg(test)]
#![allow(dead_code)]
// Native fixture hierarchy only. No production transport, IPC, or runtime linkage.
const MAX_RESPONSE:usize=4*1024*1024;
mod scoped_dispatcher {
    use serde::Serialize;
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
    #[serde(rename_all="snake_case")]
    enum Access{None,ReadOnly,Full}
    mod workspace_projection;
    mod presentation_policy;
}
