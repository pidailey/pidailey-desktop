//! Dormant native presentation policy fixture, never a runtime activation API.
//! Only trusted native code could supply the typed facts; no renderer IPC,
//! credential material, URL parsing, command execution or account proof here.
use super::Access;

// Stays false until a separately reviewed release implements the native origin
// verifier, authenticated runtime, account/owner proof and local UI integration.
const LOCAL_RUNTIME_ACTIVATED: bool = false;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Surface {
    ExistingExternal,
    VerifiedDedicatedLocalDocument,
    Unverified,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum RuntimeSupport {
    Verified,
    Unavailable,
    Unknown,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum AccountEvidence {
    Pending,
    Denied,
    Confirmed {
        generation: u64,
        fresh: bool,
        same_account: bool,
        approved: bool,
        access: Access,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct NativeFacts {
    surface: Surface,
    runtime: RuntimeSupport,
    generation: u64,
    owner_release_approved: bool,
    bundle_verified: bool,
    // Facts originate in verified native state, never from the renderer.
    account: AccountEvidence,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CandidateState {
    PreserveExistingExternal,
    Unavailable,
    AwaitingAccount,
    EligibleForFutureReview,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Presentation {
    PreserveExistingExternal,
    SystemControlsOnly,
    LocalWorkspaceControls,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Decision {
    candidate: CandidateState,
    local_runtime_active: bool,
    presentation: Presentation,
    server_indicator_visible: bool,
    cmd_icon_visible: bool,
}

fn evaluate(facts: NativeFacts) -> Decision {
    if facts.surface == Surface::ExistingExternal {
        // The historical external startup/window path is untouched.
        return Decision {
            candidate: CandidateState::PreserveExistingExternal,
            local_runtime_active: false,
            presentation: Presentation::PreserveExistingExternal,
            server_indicator_visible: false,
            cmd_icon_visible: false,
        };
    }
    let prerequisites = facts.surface == Surface::VerifiedDedicatedLocalDocument
        && facts.runtime == RuntimeSupport::Verified
        && facts.generation != 0
        && facts.owner_release_approved
        && facts.bundle_verified;
    let account_confirmed = matches!(
        facts.account,
        AccountEvidence::Confirmed {
            generation,
            fresh: true,
            same_account: true,
            approved: true,
            access: Access::ReadOnly | Access::Full,
        } if generation == facts.generation && generation != 0
    );
    let candidate = if !prerequisites {
        CandidateState::Unavailable
    } else if account_confirmed {
        CandidateState::EligibleForFutureReview
    } else {
        CandidateState::AwaitingAccount
    };
    // No combination of synthetic or runtime facts activates this fixture.
    let active = LOCAL_RUNTIME_ACTIVATED
        && candidate == CandidateState::EligibleForFutureReview;
    Decision {
        candidate,
        local_runtime_active: active,
        presentation: if active {
            Presentation::LocalWorkspaceControls
        } else {
            Presentation::SystemControlsOnly
        },
        // Visibility is presentation only, not SDK launch authority or a
        // connection-success assertion. Both remain hidden under closed gate.
        server_indicator_visible: active,
        cmd_icon_visible: active,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ready() -> NativeFacts {
        NativeFacts {
            surface: Surface::VerifiedDedicatedLocalDocument,
            runtime: RuntimeSupport::Verified,
            generation: 7,
            owner_release_approved: true,
            bundle_verified: true,
            account: AccountEvidence::Confirmed {
                generation: 7, fresh: true, same_account: true, approved: true,
                access: Access::Full,
            },
        }
    }
    fn inactive(d: Decision) {
        assert!(!d.local_runtime_active);
        assert!(!d.server_indicator_visible);
        assert!(!d.cmd_icon_visible);
        assert_ne!(d.presentation, Presentation::LocalWorkspaceControls);
    }
    #[test]
    fn closed_release_even_with_all_future_prerequisites() {
        let d=evaluate(ready());
        assert_eq!(d.candidate,CandidateState::EligibleForFutureReview);
        assert_eq!(d.presentation,Presentation::SystemControlsOnly);
        inactive(d);
    }
    #[test]
    fn unsafe_surface_runtime_and_bundle_never_eligible() {
        let f=ready();
        for invalid in [
            NativeFacts{surface:Surface::Unverified,..f},
            NativeFacts{runtime:RuntimeSupport::Unknown,..f},
            NativeFacts{runtime:RuntimeSupport::Unavailable,..f},
            NativeFacts{generation:0,..f},
            NativeFacts{owner_release_approved:false,..f},
            NativeFacts{bundle_verified:false,..f},
        ] {
            let d=evaluate(invalid);
            assert_eq!(d.candidate,CandidateState::Unavailable);
            inactive(d);
        }
    }
    #[test]
    fn logout_expiry_denial_generation_and_account_change_reset() {
        let f=ready();
        for invalid in [
            AccountEvidence::Pending,
            AccountEvidence::Denied,
            AccountEvidence::Confirmed{generation:8,fresh:true,same_account:true,approved:true,access:Access::Full},
            AccountEvidence::Confirmed{generation:7,fresh:false,same_account:true,approved:true,access:Access::Full},
            AccountEvidence::Confirmed{generation:7,fresh:true,same_account:false,approved:true,access:Access::Full},
            AccountEvidence::Confirmed{generation:7,fresh:true,same_account:true,approved:false,access:Access::Full},
            AccountEvidence::Confirmed{generation:7,fresh:true,same_account:true,approved:true,access:Access::None},
        ] {
            let d=evaluate(NativeFacts{account:invalid,..f});
            assert_eq!(d.candidate,CandidateState::AwaitingAccount);
            inactive(d);
        }
        let d=evaluate(NativeFacts{generation:8,..f});
        assert_eq!(d.candidate,CandidateState::AwaitingAccount);
        inactive(d);
    }
    #[test]
    fn read_only_is_presentation_eligible_not_an_action_grant() {
        let f=ready();
        let d=evaluate(NativeFacts{account:AccountEvidence::Confirmed{
            generation:7,fresh:true,same_account:true,approved:true,access:Access::ReadOnly},..f});
        assert_eq!(d.candidate,CandidateState::EligibleForFutureReview);
        inactive(d);
    }
    #[test]
    fn existing_external_startup_is_always_preserved() {
        let f=ready();
        let d=evaluate(NativeFacts{surface:Surface::ExistingExternal,..f});
        assert_eq!(d.candidate,CandidateState::PreserveExistingExternal);
        assert_eq!(d.presentation,Presentation::PreserveExistingExternal);
        inactive(d);
    }
}
