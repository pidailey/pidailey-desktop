// Native browser-assisted account authorization. This module owns all native
// credential material; web content receives only sanitized presentation state.
// Calls happen on a native blocking worker, never on the GUI event loop.
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use reqwest::{blocking::{Client, Response}, redirect::Policy, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{collections::HashSet, fmt, io::Read, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};
use zeroize::Zeroizing;
use crate::desktop_session_vault::{self, GateLease, SavedSession};
use crate::server_lifecycle::{self, Intent, ConfirmRequest, Pending as LifecyclePending, VisibilityFence};
use std::path::{Path,PathBuf};

const ORIGIN: &str = "https://workflow.pidailey.workers.dev";
const START: &str = "/api/auth/desktop/start";
const EXCHANGE: &str = "/api/auth/desktop/exchange";
const SESSION: &str = "/api/auth/desktop/session";
const LOGOUT: &str = "/api/auth/desktop/logout";
const SERVER_RUNS: &str = "/api/desktop/server-runs";
const MAX_RESPONSE: u64 = 8192;
const MAX_SERVER_RUNS_RESPONSE: u64 = 256 * 1024;
const MAX_FRAMEWORK_LIST_RESPONSE: u64 = 16 * 1024;
const LIFECYCLE_PREPARE:&str="/api/desktop/server-lifecycle/prepare";
const LIFECYCLE_CONFIRM:&str="/api/desktop/server-lifecycle/confirm";
const FRESH_FOR: Duration = Duration::from_secs(60);
const MAX_SESSION_SECONDS: u64 = 8 * 60 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthError { Network, Unavailable, Invalid, NotSignedIn, Busy, PendingExpired, RateLimited, RevocationUnconfirmed, SavedSessionUnavailable, SavedLogoutUnconfirmed, LifecycleReviewInvalid, LifecycleOutcomeUnconfirmed }
impl fmt::Display for AuthError {
    fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result {
        f.write_str(match self {
            Self::Network=>"Cannot reach Pidailey. Check the connection and try again.",
            Self::Unavailable=>"Desktop sign-in is temporarily unavailable.",
            Self::Invalid=>"The sign-in response is invalid. Start again.",
            Self::NotSignedIn=>"Sign in to Pidailey.",
            Self::Busy=>"Finish or cancel the existing sign-in first.",
            Self::PendingExpired=>"The sign-in expired. Start again.",
            Self::RateLimited=>"Too many sign-in attempts. Try again later.",
            Self::RevocationUnconfirmed=>"Signed out locally. Server revocation could not be confirmed.",
            Self::SavedSessionUnavailable=>"Secure saved sign-in is unavailable. Sign in normally or retry the saved sign-in.",
            Self::SavedLogoutUnconfirmed=>"Signed out locally. Saved sign-in removal could not be confirmed; server logout may also be incomplete.",
            Self::LifecycleReviewInvalid=>"The Server run review is unavailable or changed. Refresh and review again.",
            Self::LifecycleOutcomeUnconfirmed=>"The Server run outcome could not be confirmed. Refresh before reviewing again."
        })
    }
}
impl std::error::Error for AuthError {}

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct AccountSnapshot {
    pub account_id:String,
    pub email:String,
    pub status:String,
    pub access:String,
    pub revision:u64,
}
impl AccountSnapshot {
    fn valid(&self)->bool {
        base64url_exact(&self.account_id,22,16)
            && self.email.len()>3 && self.email.len()<=254 && self.email.is_ascii()
            && self.email.contains('@') && !self.email.chars().any(char::is_control)
            && self.revision>0 && self.revision<=9_007_199_254_740_991
            && matches!(self.status.as_str(),"approved"|"pending")
            && matches!(self.access.as_str(),"none"|"read_only"|"full")
            && (self.status=="approved"||self.access=="none")
    }
    pub fn has_workspace_access(&self)->bool {
        self.status=="approved" && matches!(self.access.as_str(),"read_only"|"full")
    }
}
#[derive(Serialize)]
pub struct VerifiedPrincipal {
    pub account_id:String,
    pub account_revision:u64,
    pub generation:u64,
    pub expires_at:u64,
    pub access:String,
    pub agent_id:Option<String>,
}
pub struct BrowserLogin {
    /// Open with a trusted native action. Do not expose the URL to remote content.
    pub approval_url:String,
    pub pairing_code:String,
    pub expires_in:u64,
}
pub enum LoginProgress { Pending, Verified(AccountSnapshot) }
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ServerRuns {
    pub schema:u8,
    pub mode:String,
    pub pipeline:String,
    pub runs:Vec<ServerRun>,
    pub freshness:ServerFreshness,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ServerRun {
    pub run_id:String,
    pub graph:String,
    pub revision:Option<u64>,
    pub steps:Vec<ServerStep>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ServerStep {
    pub id:String,
    pub state:String,
    pub agent:Option<String>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ServerFreshness {
    pub observed_at:Option<String>,
    pub stale:bool,
}
/// Native generic framework list is deliberately separate from Video. Every
/// allowed selection maps to a complete immutable endpoint; never interpolate
/// renderer text into a request path.
fn framework_endpoint(pipeline:&str)->Option<&'static str>{
    match pipeline {
        "builder"=>Some("/api/desktop/server-framework/builder"),
        "software"=>Some("/api/desktop/server-framework/software"),
        "research"=>Some("/api/desktop/server-framework/research"),
        "projects"=>Some("/api/desktop/server-framework/projects"),
        "orchestration"=>Some("/api/desktop/server-framework/orchestration"),
        "data-analysis"=>Some("/api/desktop/server-framework/data-analysis"),
        "security"=>Some("/api/desktop/server-framework/security"),
        "design"=>Some("/api/desktop/server-framework/design"),
        "marketing"=>Some("/api/desktop/server-framework/marketing"),
        "documents"=>Some("/api/desktop/server-framework/documents"),
        "game-development"=>Some("/api/desktop/server-framework/game-development"),
        "support"=>Some("/api/desktop/server-framework/support"),
        "audio"=>Some("/api/desktop/server-framework/audio"),
        "education"=>Some("/api/desktop/server-framework/education"),
        "e-commerce"=>Some("/api/desktop/server-framework/e-commerce"),
        _=>None,
    }
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ServerFrameworkRuns {
    pub schema:u8,
    pub mode:String,
    pub pipeline:String,
    pub runs:Vec<ServerFrameworkRun>,
    pub freshness:ServerFrameworkFreshness,
    pub detail_available:bool,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ServerFrameworkRun {pub run_id:String}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ServerFrameworkFreshness {pub observed_at:String,pub stale:bool}
impl ServerFrameworkRuns {
    fn valid(&self,requested:&str,now:u64)->bool{
        if self.schema!=1||self.mode!="server"||self.pipeline!=requested||framework_endpoint(requested).is_none()
            ||self.runs.len()>100||self.detail_available||self.freshness.stale{return false}
        let stamp=&self.freshness.observed_at;
        if stamp.len()!=24||!stamp.is_ascii()||!stamp.ends_with('Z')||stamp.as_bytes()[19]!=b'.'{return false}
        let Ok(parsed)=time::OffsetDateTime::parse(stamp,&time::format_description::well_known::Rfc3339) else{return false};
        let Ok(epoch)=u64::try_from(parsed.unix_timestamp()) else{return false};
        // Bound old or wildly future success responses. The auth clock already
        // has a stricter skew guard; 120s accommodates ordinary transit/skew.
        if epoch.abs_diff(now)>120{return false}
        let mut used=HashSet::new();
        self.runs.iter().all(|r|{
            let id=r.run_id.as_str();let bytes=id.as_bytes();
            !bytes.is_empty()&&bytes.len()<=64&&bytes.first().is_some_and(|c|c.is_ascii_lowercase()||c.is_ascii_digit())
                &&bytes.iter().all(|c|c.is_ascii_lowercase()||c.is_ascii_digit()||*c==b'-')
                &&!matches!(id,"constructor"|"prototype"|"__proto__")&&used.insert(id)
        })
    }
}
impl ServerRuns {
    fn valid(&self)->bool{
        if self.schema!=1||self.mode!="server"||self.pipeline!="video"||self.runs.len()>100{return false}
        if let Some(observed)=self.freshness.observed_at.as_deref(){
            if observed.len()>32||time::OffsetDateTime::parse(observed,&time::format_description::well_known::Rfc3339).is_err(){return false}
        }else if !self.freshness.stale{return false}
        let mut ids=HashSet::new();
        self.runs.iter().all(|run|{
            let ids_expected:&[&str]=match run.graph.as_str(){
                "short-v7"|"video-v8-reference"=>&["01-reference","02-voiceover","03-production","04-upload"],
                "video-v8-topic"=>&["01-research","02-storyboard","03-voiceover","04-assembly","05-render","06-upload"],
                "clip-v9"=>&["01-autoclip","02-upload"],
                _=>return false,
            };
            !run.run_id.is_empty()&&run.run_id.len()<=100&&run.run_id.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'-')
                &&ids.insert(run.run_id.as_str())
                &&run.revision.is_none_or(|v|v>0&&v<=9_007_199_254_740_991)
                &&run.steps.len()==ids_expected.len()
                &&run.steps.iter().zip(ids_expected).all(|(step,id)|step.id==*id
                    &&matches!(step.state.as_str(),"pending"|"claimed"|"done"|"blocked")
                    &&step.agent.as_deref().is_none_or(|a|matches!(a,"Gemini"|"ChatGPT"|"Claude"|"Muse")))
        })
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StartReply { attempt:String, expires_in:u64 }
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExchangeReply { token:String, account:AccountSnapshot, expires_in:u64, expires_at:u64 }
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StatusReply { account:AccountSnapshot, expires_in:u64, expires_at:u64, #[serde(default)] server_lifecycle_available:bool }
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PendingReply { status:String }
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LogoutReply { ok:bool }

struct Attempt { id:String, verifier:Zeroizing<String>, deadline:Instant }
struct Session {
    token:Zeroizing<String>, account_id:String,
    // Server epoch is an immutable identity fence, not a PC-clock deadline.
    expires_at:u64, deadline:Instant, local_expires_at:Option<u64>,
}
impl Session {
    fn new(token:Zeroizing<String>,account_id:String,expires_at:u64,deadline:Instant)->Self {
        Self{token,account_id,expires_at,deadline,local_expires_at:None}
    }
    fn remaining(&self)->Option<Duration>{self.deadline.checked_duration_since(Instant::now()).filter(|d|!d.is_zero())}
    fn server_now(&self)->Result<u64,AuthError>{
        // Conservative server-clock estimate derived from authenticated TTL.
        let remaining=self.remaining().ok_or(AuthError::NotSignedIn)?;
        self.expires_at.checked_sub(remaining.as_secs()).ok_or(AuthError::Invalid)
    }
    fn project_local_expiry(&mut self,local_now:u64)->Result<(u64,bool),AuthError>{
        let remaining=self.remaining().ok_or(AuthError::NotSignedIn)?.as_secs();
        if remaining==0{return Err(AuthError::NotSignedIn)}
        let candidate=local_now.checked_add(remaining).ok_or(AuthError::Invalid)?;
        // Local child processes use their own device epoch. A material clock
        // change or tighter deadline invalidates the old generation. Small
        // rounding variation is not a new session; native monotonic expiry
        // and the actual server are still checked for every authority use.
        let old=self.local_expires_at;
        let changed=old.is_some_and(|e|e<=local_now||e.abs_diff(candidate)>2);
        if old.is_none()||changed{self.local_expires_at=Some(candidate);}
        Ok((self.local_expires_at.unwrap_or(candidate),changed))
    }
}
pub struct DesktopAuth {
    client:Client,
    attempt:Option<Attempt>,
    session:Option<Session>,
    verified:Option<(AccountSnapshot,Instant)>,
    generation:u64,
    vault_marker:Option<PathBuf>,
    remembered_revision:Option<u64>,
    restore_blocked:bool,
    server_lifecycle_enabled:bool,
    lifecycle_pending:Option<LifecyclePending>,
}
fn base64url_exact(s:&str,digits:usize,bytes:usize)->bool {
    let canonical_tail=match bytes {
        16=>b"AQgw".as_slice(),
        32=>b"AEIMQUYcgkosw048".as_slice(),
        _=>return false,
    };
    s.len()==digits && s.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'||b==b'_')
        && s.as_bytes().last().is_some_and(|b|canonical_tail.contains(b))
}
fn current_unix()->Result<u64,AuthError> {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d|d.as_secs()).map_err(|_|AuthError::Invalid)
}
// Trust only the pinned HTTPS server's bounded relative lifetime. Measure from
// before the request, not receipt, so network delays cannot extend authority.
fn expiry_shape(expires_in:u64,expires_at:u64)->bool{
    expires_in>0 && expires_in<=MAX_SESSION_SECONDS && expires_at>expires_in
}
fn verified_deadline(started:Instant,expires_in:u64,expires_at:u64)->Result<Instant,AuthError>{
    if !expiry_shape(expires_in,expires_at){return Err(AuthError::Invalid)}
    let deadline=started.checked_add(Duration::from_secs(expires_in)).ok_or(AuthError::Invalid)?;
    if deadline<=Instant::now(){return Err(AuthError::NotSignedIn)}
    Ok(deadline)
}
fn parse<T:serde::de::DeserializeOwned>(response:Response)->Result<T,AuthError>{
    parse_bounded(response,MAX_RESPONSE)
}
fn parse_bounded<T:serde::de::DeserializeOwned>(response:Response,max:u64)->Result<T,AuthError>{
    let json_type=response.headers().get(reqwest::header::CONTENT_TYPE).and_then(|h|h.to_str().ok())
        .and_then(|v|v.split(';').next()).map(|v|v.eq_ignore_ascii_case("application/json")).unwrap_or(false);
    if !json_type||response.content_length().is_some_and(|n|n>max){return Err(AuthError::Invalid)}
    // Responses can contain the initial native bearer. Zero the parse buffer.
    let mut bytes=Zeroizing::new(Vec::new());
    response.take(max+1).read_to_end(&mut bytes).map_err(|_|AuthError::Network)?;
    if bytes.len() as u64>max{return Err(AuthError::Invalid)}
    serde_json::from_slice(&bytes).map_err(|_|AuthError::Invalid)
}
fn failure(status:StatusCode)->AuthError {
    match status {
        StatusCode::UNAUTHORIZED=>AuthError::NotSignedIn,
        StatusCode::TOO_MANY_REQUESTS=>AuthError::RateLimited,
        StatusCode::BAD_REQUEST=>AuthError::Invalid,
        _=>AuthError::Unavailable,
    }
}
impl DesktopAuth {
    pub fn new()->Result<Self,AuthError>{
        let client=Client::builder().redirect(Policy::none()).connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(15)).https_only(true)
            .build().map_err(|_|AuthError::Unavailable)?;
        Ok(Self{client,attempt:None,session:None,verified:None,generation:0,vault_marker:None,remembered_revision:None,restore_blocked:false,server_lifecycle_enabled:false,lifecycle_pending:None})
    }
    fn bump(&mut self)->Result<(),AuthError> {
        self.generation=self.generation.checked_add(1).ok_or(AuthError::Invalid)?;
        Ok(())
    }
    pub fn server_lifecycle_available(&self)->bool{
        self.server_lifecycle_enabled&&self.snapshot().is_some_and(|a|a.status=="approved"&&a.access=="full")
    }
    fn clear_lifecycle(&mut self){self.server_lifecycle_enabled=false;self.lifecycle_pending=None;}
    /// A retained bearer may be refreshed or revoked, but is never presentation authority.
    pub fn session_recovery_pending(&self)->bool { self.session.is_some()&&self.fresh_for_seconds().is_none() }
    pub fn has_pending(&self)->bool {self.attempt.as_ref().is_some_and(|a|Instant::now()<a.deadline)}
    pub fn snapshot(&self)->Option<&AccountSnapshot>{
        let session=self.session.as_ref()?;
        session.remaining()?;
        let (a,at)=self.verified.as_ref()?;
        (at.elapsed()<FRESH_FOR).then_some(a)
    }
    /// Valid only for current fresh verified presentation (even pending/None).
    pub fn verified_generation(&self)->Option<u64>{self.snapshot().map(|_|self.generation)}
    pub fn fresh_for_seconds(&self)->Option<u64>{
        self.snapshot()?;
        let session=self.session.as_ref()?;
        let (_,checked)=self.verified.as_ref()?;
        let remaining=FRESH_FOR.checked_sub(checked.elapsed())?.as_secs()
            .min(session.remaining()?.as_secs());
        (remaining>0).then_some(remaining)
    }
    /// A native app-local path generated once by Rust, never from WebView.
    /// Configuration itself does not read an OS credential or create a file.
    pub fn configure_session_vault(&mut self,marker:&Path)->Result<(),AuthError>{
        if !desktop_session_vault::valid_marker_path(marker){
            return Err(AuthError::SavedSessionUnavailable)
        }
        if self.vault_marker.as_ref().is_some_and(|old|old.as_path()!=marker){return Err(AuthError::SavedSessionUnavailable)}
        self.vault_marker=Some(marker.to_owned());Ok(())
    }
    /// Adapter capability only: this does not probe whether the OS store is unlocked.
    pub fn session_vault_supported(&self)->bool{
        desktop_session_vault::adapter_supported()
            &&self.vault_marker.as_deref().is_some_and(desktop_session_vault::valid_marker_path)
    }
    /// Nonsecret durable preference hint only, no credential-store access.
    pub fn saved_resume_available(&self)->bool{
        self.session_vault_supported()&&!self.restore_blocked&&self.session.is_none()&&!self.has_pending()
            &&self.vault_marker.as_deref().is_some_and(desktop_session_vault::saved_resume_marker)
    }
    pub fn remembered_session_active(&self)->bool {
        self.remembered_revision.is_some() && self.snapshot().is_some()
    }
    fn vault_gate(&self)->Result<GateLease,AuthError>{
        GateLease::acquire(self.vault_marker.as_deref().ok_or(AuthError::SavedSessionUnavailable)?)
            .map_err(|_|AuthError::SavedSessionUnavailable)
    }
    /// Explicit user opt-in from a trusted native action after real login.
    /// The caller never obtains any credential or account selector.
    pub fn remember_current_session(&mut self)->Result<(),AuthError>{
        let account=self.verify()?;
        let session=self.session.as_ref().ok_or(AuthError::NotSignedIn)?;
        desktop_session_vault::prepare_remember_root(self.vault_marker.as_deref().ok_or(AuthError::SavedSessionUnavailable)?)
            .map_err(|_|AuthError::SavedSessionUnavailable)?;
        let gate=self.vault_gate()?;
        self.remembered_revision=None;self.restore_blocked=true;
        gate.remember(session.token.as_str(),&session.account_id,account.revision,session.expires_at,session.server_now()?)
            .map_err(|_|AuthError::SavedSessionUnavailable)?;
        self.remembered_revision=Some(account.revision);self.restore_blocked=false;Ok(())
    }
    /// Explicit "Resume saved sign-in" action only. No current session or
    /// principal is installed until real HTTPS status verifies every field.
    pub fn restore_session(&mut self)->Result<Option<AccountSnapshot>,AuthError>{
        if self.session.is_some()||self.has_pending() {return Err(AuthError::Busy)}
        if self.restore_blocked{return Ok(None)}
        self.attempt=None;self.verified=None;self.remembered_revision=None;self.clear_lifecycle();
        let gate=self.vault_gate()?;
        let saved=match gate.restore_for_verification(){
            Ok(Some(saved))=>saved,
            Ok(None)=>return Ok(None),
            Err(_)=>return Err(AuthError::SavedSessionUnavailable),
        };
        let started=Instant::now();
        let reply=match self.fetch_status(saved.bearer.as_str()){
            Ok(reply)=>reply,
            Err(error) if matches!(error,AuthError::NotSignedIn|AuthError::Invalid)=>{
                self.restore_blocked=true;
                gate.forget().map_err(|_|AuthError::SavedSessionUnavailable)?;
                return Err(error)
            },
            Err(error)=>return Err(error), // network outage: no authority; explicit retry only
        };
        let capability=reply.server_lifecycle_available;
        let deadline=verified_deadline(started,reply.expires_in,reply.expires_at)?;
        let account=match validate_saved_status(&saved,reply){
            Ok(a)=>a,
            Err(error)=>{
                self.restore_blocked=true;
                gate.forget().map_err(|_|AuthError::SavedSessionUnavailable)?;
                return Err(error)
            }
        };
        self.bump()?;
        self.remembered_revision=Some(account.revision);
        self.session=Some(Session::new(saved.bearer,saved.account_id,saved.expires_at,deadline));
        self.verified=Some((account.clone(),Instant::now()));
        self.server_lifecycle_enabled=capability&&account.status=="approved"&&account.access=="full";
        Ok(Some(account))
    }
    /// Disable future resume first, then remove only this native OS entry.
    /// The in-memory active session is otherwise retained until sign-out.
    pub fn forget_saved_session(&mut self)->Result<(),AuthError>{
        self.restore_blocked=true;self.remembered_revision=None;
        self.vault_gate()?.forget().map_err(|_|AuthError::SavedSessionUnavailable)
    }
    fn clear_if_configured(&mut self)->Result<(),AuthError>{
        let remembered=self.remembered_revision.is_some();
        self.restore_blocked=true;self.remembered_revision=None;
        let Some(marker)=self.vault_marker.as_ref() else{return Ok(())};
        // Memory-only sign-ins with no resume marker never access the OS store.
        if !remembered {
            match std::fs::symlink_metadata(marker){
                Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok(()),
                Err(_)=>return Err(AuthError::SavedSessionUnavailable),
                Ok(_)=>{}
            }
        }
        self.vault_gate()?.forget().map_err(|_|AuthError::SavedSessionUnavailable)
    }
    fn invalidate_session(&mut self)->Result<(),AuthError>{
        self.session=None;self.verified=None;self.clear_lifecycle();self.bump()?;
        self.clear_if_configured()
    }
    fn fetch_status(&self,token:&str)->Result<StatusReply,AuthError>{
        let response=self.client.get(format!("{ORIGIN}{SESSION}")).header("x-pidailey-desktop-features","server-lifecycle-v1").bearer_auth(token).send().map_err(|_|AuthError::Network)?;
        if response.status()!=StatusCode::OK{return Err(failure(response.status()))}
        parse(response)
    }
    pub fn start(&mut self)->Result<BrowserLogin,AuthError>{
        if self.session.is_some(){return Err(AuthError::Busy)}
        self.clear_lifecycle();
        // A fresh browser sign-in supersedes a previous saved account. A
        // previously denied/missing gate never loads or reuses a token.
        if let Some(marker)=self.vault_marker.as_ref(){
            match std::fs::symlink_metadata(marker){
                Ok(_)=>{
                    let gate=self.vault_gate()?;
                    if gate.allowed().map_err(|_|AuthError::SavedSessionUnavailable)?{
                        gate.forget().map_err(|_|AuthError::SavedSessionUnavailable)?;
                    }
                },
                Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{},
                Err(_)=>return Err(AuthError::SavedSessionUnavailable),
            }
        }
        self.restore_blocked=true;self.remembered_revision=None;
        self.attempt=None;self.verified=None;self.bump()?;
        let mut raw=Zeroizing::new([0u8;32]);
        getrandom::fill(&mut *raw).map_err(|_|AuthError::Unavailable)?;
        let verifier=Zeroizing::new(URL_SAFE_NO_PAD.encode(&*raw));
        let digest=Sha256::digest(verifier.as_bytes());
        let challenge=URL_SAFE_NO_PAD.encode(&digest);
        let pairing_code=digest[..4].iter().map(|b|format!("{b:02X}")).collect::<String>();
        let response=self.client.post(format!("{ORIGIN}{START}"))
            .header(reqwest::header::CONTENT_TYPE,"application/json")
            .body(json!({"challenge":challenge}).to_string()).send().map_err(|_|AuthError::Network)?;
        if response.status()!=StatusCode::CREATED{return Err(failure(response.status()))}
        let reply:StartReply=parse(response)?;
        if !base64url_exact(&reply.attempt,43,32)||!(1..=600).contains(&reply.expires_in){return Err(AuthError::Invalid)}
        let approval_url=format!("{ORIGIN}/desktop-auth?attempt={}",reply.attempt);
        self.attempt=Some(Attempt{id:reply.attempt,verifier,deadline:Instant::now()+Duration::from_secs(reply.expires_in)});
        Ok(BrowserLogin{approval_url,pairing_code,expires_in:reply.expires_in})
    }
    pub fn cancel(&mut self) {self.attempt=None;}
    pub fn finish(&mut self)->Result<LoginProgress,AuthError>{
        let attempt=self.attempt.as_ref().ok_or(AuthError::PendingExpired)?;
        if Instant::now()>=attempt.deadline{self.attempt=None;return Err(AuthError::PendingExpired)}
        // The request body never enters web content, logs, process arguments, or
        // environment. reqwest owns the in-flight TLS body until send completes.
        #[derive(Serialize)]
        struct Proof<'a>{attempt:&'a str,verifier:&'a str}
        let body=Zeroizing::new(serde_json::to_string(&Proof{attempt:&attempt.id,verifier:attempt.verifier.as_str()}).map_err(|_|AuthError::Invalid)?);
        let started=Instant::now();
        let response=self.client.post(format!("{ORIGIN}{EXCHANGE}"))
            .header(reqwest::header::CONTENT_TYPE,"application/json").body(body.as_str().to_owned())
            .send().map_err(|_|AuthError::Network)?;
        if response.status()==StatusCode::ACCEPTED{
            let reply:PendingReply=parse(response)?;
            if reply.status!="pending"{return Err(AuthError::Invalid)}
            return Ok(LoginProgress::Pending)
        }
        if response.status()!=StatusCode::OK{
            let error=failure(response.status());
            if matches!(error,AuthError::Invalid|AuthError::NotSignedIn){self.attempt=None}
            return Err(error)
        }
        self.attempt=None;
        let reply:ExchangeReply=parse(response)?;
        let token=Zeroizing::new(reply.token);
        if !base64url_exact(&token,43,32)||!reply.account.valid(){return Err(AuthError::Invalid)}
        let deadline=verified_deadline(started,reply.expires_in,reply.expires_at)?;
        self.session=Some(Session::new(token,reply.account.account_id.clone(),reply.expires_at,deadline));
        self.verified=Some((reply.account.clone(),Instant::now()));
        Ok(LoginProgress::Verified(reply.account))
    }
    pub fn verify(&mut self)->Result<AccountSnapshot,AuthError>{
        let mut prior=if self.server_lifecycle_available(){self.lifecycle_pending.take()}else{None};
        self.clear_lifecycle();self.verified=None;
        let session=self.session.as_ref().ok_or(AuthError::NotSignedIn)?;
        if session.remaining().is_none(){self.invalidate_session()?;return Err(AuthError::NotSignedIn)}
        let started=Instant::now();
        let reply=match self.fetch_status(session.token.as_str()){
            Ok(reply)=>reply,
            Err(error)=>{
                if matches!(error,AuthError::NotSignedIn|AuthError::Invalid){self.invalidate_session()?;}
                return Err(error)
            }
        };
        if !reply.account.valid()||reply.account.account_id!=session.account_id||reply.expires_at!=session.expires_at
            ||!expiry_shape(reply.expires_in,reply.expires_at) {
            self.invalidate_session()?;
            return Err(AuthError::Invalid)
        }
        // Rechecks may only shorten the established monotonic lifetime.
        let next_deadline=match verified_deadline(started,reply.expires_in,reply.expires_at){Ok(d)=>d,Err(e)=>{self.invalidate_session()?;return Err(e)}};
        let session=self.session.as_mut().ok_or(AuthError::NotSignedIn)?;
        session.deadline=session.deadline.min(next_deadline);
        if session.remaining().is_none(){self.invalidate_session()?;return Err(AuthError::NotSignedIn)}
        // A changed authoritative revision may continue in memory with the
        // current server grant, but never silently renew prior save consent.
        if self.remembered_revision.is_some_and(|old|old!=reply.account.revision){self.clear_if_configured()?;}
        self.server_lifecycle_enabled=reply.server_lifecycle_available&&reply.account.status=="approved"&&reply.account.access=="full";
        if self.server_lifecycle_enabled&&prior.as_ref().is_some_and(|p|p.valid_authority(&reply.account.account_id,reply.account.revision,self.generation,self.session.as_ref().and_then(|s|s.server_now().ok()).unwrap_or(u64::MAX))){self.lifecycle_pending=prior.take();}
        self.verified=Some((reply.account.clone(),Instant::now()));
        Ok(reply.account)
    }
    pub fn verify_principal(&mut self)->Result<VerifiedPrincipal,AuthError>{
        let a=self.verify()?;
        if !a.has_workspace_access(){return Err(AuthError::NotSignedIn)}
        let (expires_at,rebased)=self.session.as_mut().ok_or(AuthError::NotSignedIn)?.project_local_expiry(current_unix()?)?;
        if rebased{self.bump()?;self.clear_lifecycle();}
        Ok(VerifiedPrincipal{account_id:a.account_id,account_revision:a.revision,generation:self.generation,
            expires_at,access:a.access,agent_id:None})
    }
    /// This is the sole additional native bearer operation. HTTP verb and
    /// URI are constants; no remote content can select a path, token, or user.
    pub fn get_server_runs(&mut self)->Result<ServerRuns,AuthError>{
        let session=self.session.as_ref().ok_or(AuthError::NotSignedIn)?;
        if session.remaining().is_none(){self.invalidate_session()?;return Err(AuthError::NotSignedIn)}
        if !self.snapshot().is_some_and(AccountSnapshot::has_workspace_access){return Err(AuthError::NotSignedIn)}
        let response=match self.client.get(format!("{ORIGIN}{SERVER_RUNS}")).bearer_auth(session.token.as_str()).send(){
            Ok(r)=>r,
            Err(_)=>{self.verified=None;self.clear_lifecycle();return Err(AuthError::Network)}
        };
        if response.status()!=StatusCode::OK{
            let status=response.status();self.verified=None;self.clear_lifecycle();
            if status==StatusCode::UNAUTHORIZED{self.invalidate_session()?;}
            return Err(if status==StatusCode::FORBIDDEN {AuthError::NotSignedIn}else{failure(status)})
        }
        let runs:ServerRuns=match parse_bounded(response,MAX_SERVER_RUNS_RESPONSE){
            Ok(r)=>r,
            Err(e)=>{self.verified=None;self.clear_lifecycle();return Err(e)}
        };
        if !runs.valid(){self.verified=None;self.clear_lifecycle();return Err(AuthError::Invalid)}
        if self.session.as_ref().ok_or(AuthError::NotSignedIn)?.remaining().is_none(){self.invalidate_session()?;return Err(AuthError::NotSignedIn)}
        if !self.snapshot().is_some_and(AccountSnapshot::has_workspace_access){self.verified=None;self.clear_lifecycle();return Err(AuthError::NotSignedIn)}
        Ok(runs)
    }
    /// Fixed selected framework read, only from a currently verified approved
    /// native session. The server independently fences the grant before/after.
    /// No additional background checks or network fallback; errors invalidate
    /// the current presentation, not expose partial list data.
    pub fn get_server_framework_runs(&mut self,pipeline:&str)->Result<ServerFrameworkRuns,AuthError>{
        let endpoint=framework_endpoint(pipeline).ok_or(AuthError::Invalid)?;
        let session=self.session.as_ref().ok_or(AuthError::NotSignedIn)?;
        if session.remaining().is_none(){self.invalidate_session()?;return Err(AuthError::NotSignedIn)}
        if !self.snapshot().is_some_and(AccountSnapshot::has_workspace_access){return Err(AuthError::NotSignedIn)}
        let response=match self.client.get(format!("{ORIGIN}{endpoint}")).bearer_auth(session.token.as_str()).send(){
            Ok(r)=>r,
            Err(_)=>{self.verified=None;self.clear_lifecycle();return Err(AuthError::Network)}
        };
        if response.status()!=StatusCode::OK{
            let status=response.status();self.verified=None;self.clear_lifecycle();
            if status==StatusCode::UNAUTHORIZED{self.invalidate_session()?;}
            return Err(if status==StatusCode::FORBIDDEN {AuthError::NotSignedIn}else{failure(status)})
        }
        let runs:ServerFrameworkRuns=match parse_bounded(response,MAX_FRAMEWORK_LIST_RESPONSE){
            Ok(r)=>r,
            Err(e)=>{self.verified=None;self.clear_lifecycle();return Err(e)}
        };
        let now=self.session.as_ref().ok_or(AuthError::NotSignedIn)?.server_now()?;
        if !runs.valid(pipeline,now){self.verified=None;self.clear_lifecycle();return Err(AuthError::Invalid)}
        if self.session.as_ref().ok_or(AuthError::NotSignedIn)?.remaining().is_none(){
            self.invalidate_session()?;return Err(AuthError::NotSignedIn)
        }
        if !self.snapshot().is_some_and(AccountSnapshot::has_workspace_access){self.verified=None;self.clear_lifecycle();return Err(AuthError::NotSignedIn)}
        Ok(runs)
    }
    /// Fixed native read-only prepare. One short-lived, account-scoped native
    /// review is kept in memory; no renderer receives the server HMAC.
    pub fn prepare_server_lifecycle(&mut self,intent:Intent,fence:&VisibilityFence,epoch:u64)->Result<serde_json::Value,AuthError>{
        self.lifecycle_pending=None;
        if !intent.valid()||!self.server_lifecycle_available()||!fence.matches(epoch){return Err(AuthError::LifecycleReviewInvalid)}
        let account=self.snapshot().cloned().ok_or(AuthError::NotSignedIn)?;
        let session=self.session.as_ref().ok_or(AuthError::NotSignedIn)?;
        let body=serde_json::to_string(&intent).map_err(|_|AuthError::LifecycleReviewInvalid)?;
        if body.len()>131072{return Err(AuthError::LifecycleReviewInvalid)}
        let response=match self.client.post(format!("{ORIGIN}{LIFECYCLE_PREPARE}")).bearer_auth(session.token.as_str()).header(reqwest::header::CONTENT_TYPE,"application/json").body(body).send(){
            Ok(r)=>r,Err(_)=>{self.verified=None;self.clear_lifecycle();return Err(AuthError::Network)}
        };
        if response.status()!=StatusCode::OK{
            if response.status()==StatusCode::UNAUTHORIZED{self.invalidate_session()?;}
            return Err(AuthError::LifecycleReviewInvalid)
        }
        let reply:server_lifecycle::PrepareReply=parse(response).map_err(|_|AuthError::LifecycleReviewInvalid)?;
        if !self.server_lifecycle_available()||!fence.matches(epoch){return Err(AuthError::LifecycleReviewInvalid)}
        let mut nonce=[0u8;16];getrandom::fill(&mut nonce).map_err(|_|AuthError::Unavailable)?;
        let pending=LifecyclePending::new(URL_SAFE_NO_PAD.encode(nonce),intent,reply,self.session.as_ref().ok_or(AuthError::NotSignedIn)?.server_now()?,account.account_id,account.revision,self.generation,epoch).ok_or(AuthError::LifecycleReviewInvalid)?;
        if !pending.matches_visibility(fence,epoch){return Err(AuthError::LifecycleReviewInvalid)}
        let view=pending.view();self.lifecycle_pending=Some(pending);Ok(view)
    }
    /// Native one-use confirmation consumes review before any possible send.
    /// New exact account verification on user action (never background). An
    /// uncertain mutation is reported, not automatically retried or redirected.
    pub fn confirm_server_lifecycle(&mut self,request:ConfirmRequest,fence:&VisibilityFence,epoch:u64)->Result<server_lifecycle::CommitReply,AuthError>{
        let pending=self.lifecycle_pending.take().ok_or(AuthError::LifecycleReviewInvalid)?;
        if !self.server_lifecycle_available()||!pending.matches_visibility(fence,epoch){return Err(AuthError::LifecycleReviewInvalid)}
        let body=pending.confirmed_body(&request).ok_or(AuthError::LifecycleReviewInvalid)?;
        let account=self.verify()?;
        if !self.server_lifecycle_available()||!pending.valid_authority(&account.account_id,account.revision,self.generation,self.session.as_ref().ok_or(AuthError::NotSignedIn)?.server_now()?)||!pending.matches_visibility(fence,epoch){return Err(AuthError::LifecycleReviewInvalid)}
        let session=self.session.as_ref().ok_or(AuthError::NotSignedIn)?;
        if !pending.matches_visibility(fence,epoch){return Err(AuthError::LifecycleReviewInvalid)}
        let response=match self.client.post(format!("{ORIGIN}{LIFECYCLE_CONFIRM}")).bearer_auth(session.token.as_str()).header(reqwest::header::CONTENT_TYPE,"application/json").body(body.to_string()).send(){
            Ok(r)=>r,Err(_)=>{self.verified=None;self.clear_lifecycle();return Err(AuthError::LifecycleOutcomeUnconfirmed)}
        };
        let status=response.status();
        if status!=StatusCode::OK{
            self.verified=None;self.clear_lifecycle();
            if status==StatusCode::UNAUTHORIZED{self.invalidate_session()?;}
            return Err(if matches!(status,StatusCode::BAD_REQUEST|StatusCode::FORBIDDEN|StatusCode::CONFLICT|StatusCode::UNAUTHORIZED){AuthError::LifecycleReviewInvalid}else{AuthError::LifecycleOutcomeUnconfirmed})
        }
        let reply:server_lifecycle::CommitReply=match parse(response){Ok(r)=>r,Err(_)=>{self.verified=None;self.clear_lifecycle();return Err(AuthError::LifecycleOutcomeUnconfirmed)}};
        if !pending.validate_commit(&reply)||!self.server_lifecycle_available(){self.verified=None;self.clear_lifecycle();return Err(AuthError::LifecycleOutcomeUnconfirmed)}
        Ok(reply)
    }
    pub fn discard_server_lifecycle_review(&mut self){self.lifecycle_pending=None;}
    pub fn cancel_server_lifecycle(&mut self,id:&str)->bool{
        if self.lifecycle_pending.as_ref().is_some_and(|p|p.matches_id(id)){self.lifecycle_pending=None;true}else{false}
    }
    pub fn logout(&mut self)->Result<(),AuthError>{
        self.attempt=None;self.verified=None;self.clear_lifecycle();
        let session=self.session.take();self.bump()?;
        // Deny+delete saved authority first; always attempt server revocation
        // even if the OS credential store is locked or unavailable.
        let saved=self.clear_if_configured();
        let remote=(||{
            let Some(session)=session else{return Ok(())};
            let response=self.client.post(format!("{ORIGIN}{LOGOUT}")).bearer_auth(session.token.as_str())
                .send().map_err(|_|AuthError::RevocationUnconfirmed)?;
            if response.status()!=StatusCode::OK{return Err(AuthError::RevocationUnconfirmed)}
            let reply:LogoutReply=parse(response).map_err(|_|AuthError::RevocationUnconfirmed)?;
            if reply.ok{Ok(())}else{Err(AuthError::RevocationUnconfirmed)}
        })();
        if saved.is_err(){Err(AuthError::SavedLogoutUnconfirmed)}else{remote}
    }
}
fn validate_saved_status(saved:&SavedSession,reply:StatusReply)->Result<AccountSnapshot,AuthError>{
    if !reply.account.valid()||reply.account.account_id!=saved.account_id||reply.account.revision!=saved.revision
        ||reply.expires_at!=saved.expires_at||!expiry_shape(reply.expires_in,reply.expires_at){
        return Err(AuthError::Invalid)
    }
    Ok(reply.account)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]fn retained_unverified_bearer_is_recovery_only(){
        let mut auth=DesktopAuth::new().unwrap();
        assert!(!auth.session_recovery_pending());
        let id=URL_SAFE_NO_PAD.encode([1u8;16]);
        auth.session=Some(Session::new(Zeroizing::new(URL_SAFE_NO_PAD.encode([2u8;32])),id.clone(),current_unix().unwrap()+300,Instant::now()+Duration::from_secs(300)));
        assert!(auth.session_recovery_pending());
        assert!(auth.snapshot().is_none());assert!(auth.verified_generation().is_none());assert!(!auth.server_lifecycle_available());
        auth.verified=Some((AccountSnapshot{account_id:id,email:"test@example.test".into(),status:"approved".into(),access:"full".into(),revision:1},Instant::now()-FRESH_FOR));
        assert!(auth.session_recovery_pending());assert!(auth.snapshot().is_none());
        auth.invalidate_session().unwrap();
        assert!(!auth.session_recovery_pending());assert!(auth.snapshot().is_none());
    }
    #[test]fn server_lifetime_is_independent_of_device_wall_clock(){
        let started=Instant::now();let server_expiry=1_900_000_000;
        let deadline=verified_deadline(started,600,server_expiry).unwrap();
        let mut session=Session::new(Zeroizing::new(URL_SAFE_NO_PAD.encode([2u8;32])),URL_SAFE_NO_PAD.encode([1u8;16]),server_expiry,deadline);
        assert!((server_expiry-600..=server_expiry-598).contains(&session.server_now().unwrap()));
        let (first,changed)=session.project_local_expiry(1_000_000).unwrap();assert!(!changed);assert!((1_000_598..=1_000_600).contains(&first));
        let (second,changed)=session.project_local_expiry(2_000_000_000).unwrap();assert!(changed);assert!((2_000_000_598..=2_000_000_600).contains(&second));
        let later=verified_deadline(Instant::now(),1200,server_expiry).unwrap();session.deadline=session.deadline.min(later);assert_eq!(session.deadline,deadline);
        assert!(verified_deadline(started,0,server_expiry).is_err());assert!(verified_deadline(started,28_801,server_expiry).is_err());
        assert!(verified_deadline(Instant::now()-Duration::from_secs(10),5,server_expiry).is_err());
        session.deadline=Instant::now()-Duration::from_secs(1);assert!(session.remaining().is_none());assert!(session.project_local_expiry(1_000_000).is_err());
    }
    #[test]fn exact_live_exchange_shape_accepts_no_local_clock_requirement(){
        let token=URL_SAFE_NO_PAD.encode([9u8;32]);let id=URL_SAFE_NO_PAD.encode([7u8;16]);
        let raw=json!({"token":token,"expires_in":28800,"expires_at":1_900_000_000u64,"account":{"account_id":id,"email":"fixture@example.invalid","status":"approved","access":"full","revision":1}});
        let reply:ExchangeReply=serde_json::from_value(raw.clone()).unwrap();
        assert!(reply.account.valid());assert!(base64url_exact(&reply.token,43,32));
        assert!(verified_deadline(Instant::now(),reply.expires_in,reply.expires_at).is_ok());
        let mut unexpected=raw;unexpected["admin_override"]=json!(true);assert!(serde_json::from_value::<ExchangeReply>(unexpected).is_err());
    }
    #[test]fn canonical_token_shapes(){assert!(base64url_exact(&URL_SAFE_NO_PAD.encode([0u8;32]),43,32));assert!(!base64url_exact(&format!("{}B","A".repeat(42)),43,32));assert!(!base64url_exact(&"A".repeat(22),43,32))}
    #[test]fn fixed_server_projection_requires_canonical_graph_order(){
        let mut runs:ServerRuns=serde_json::from_value(json!({
            "schema":1,"mode":"server","pipeline":"video",
            "runs":[{"run_id":"demo","graph":"clip-v9","revision":1,"steps":[
                {"id":"01-autoclip","state":"done","agent":"Muse"},
                {"id":"02-upload","state":"pending","agent":null}]}],
            "freshness":{"observed_at":null,"stale":true}
        })).unwrap();
        assert!(runs.valid());runs.runs[0].steps.swap(0,1);assert!(!runs.valid());
        runs.runs[0].steps.swap(0,1);runs.mode="local".into();assert!(!runs.valid());runs.mode="server".into();
        runs.freshness.stale=false;assert!(!runs.valid());runs.freshness.stale=true;assert!(runs.valid());
    }
    #[test]fn framework_endpoints_and_projection_are_closed(){
        let ids=["builder","software","research","projects","orchestration","data-analysis","security","design","marketing","documents","game-development","support","audio","education","e-commerce"];
        for id in ids {assert_eq!(framework_endpoint(id),Some(format!("/api/desktop/server-framework/{id}").as_str()));}
        for bad in ["video","unknown","constructor","software/../research","%73oftware","software?x=1","SOFTWARE"] {assert!(framework_endpoint(bad).is_none());}
        let stamp="2026-01-01T00:00:00.000Z";
        let now=time::OffsetDateTime::parse(stamp,&time::format_description::well_known::Rfc3339).unwrap().unix_timestamp() as u64;
        let value=json!({"schema":1,"mode":"server","pipeline":"research","runs":[{"run_id":"actual-run"}],"freshness":{"observed_at":stamp,"stale":false},"detail_available":false});
        let check=|v:serde_json::Value|serde_json::from_value::<ServerFrameworkRuns>(v).is_ok_and(|x|x.valid("research",now));
        assert!(check(value.clone()));
        let mut x=value.clone();x["pipeline"]=json!("software");assert!(!check(x));
        let mut x=value.clone();x["detail_available"]=json!(true);assert!(!check(x));
        let mut x=value.clone();x["freshness"]["stale"]=json!(true);assert!(!check(x));
        let mut x=value.clone();x["freshness"]["observed_at"]=json!("2025-01-01T00:00:00.000Z");assert!(!check(x));
        let mut x=value.clone();x["runs"][0]["agent"]=json!("ChatGPT");assert!(!check(x));
        for id in ["../x","Upper","constructor","prototype","bad_id",""]{let mut x=value.clone();x["runs"][0]["run_id"]=json!(id);assert!(!check(x));}
        let mut x=value.clone();x["runs"]=json!([{"run_id":"x"},{"run_id":"x"}]);assert!(!check(x));
        let mut x=value.clone();x["runs"]=json!((0..101).map(|i|json!({"run_id":format!("x{i}")})).collect::<Vec<_>>());assert!(!check(x));
    }
    #[test]fn lifecycle_capability_default_off_and_no_session_no_network(){
        let mut auth=DesktopAuth::new().unwrap();assert!(!auth.server_lifecycle_available());
        let i:Intent=serde_json::from_value(json!({"action":"delete","pipeline":"research","run":"native-demo"})).unwrap();
        let fence=VisibilityFence::default();
        assert!(matches!(auth.prepare_server_lifecycle(i,&fence,fence.capture().unwrap()),Err(AuthError::LifecycleReviewInvalid)));
        assert!(!auth.cancel_server_lifecycle("unknown"));
        let value=json!({"account":{"account_id":URL_SAFE_NO_PAD.encode([0;16]),"email":"test@example.test","status":"approved","access":"full","revision":1},"expires_in":300,"expires_at":500});
        assert!(!serde_json::from_value::<StatusReply>(value.clone()).unwrap().server_lifecycle_available);
        let mut with=value;with["server_lifecycle_available"]=json!(true);
        assert!(serde_json::from_value::<StatusReply>(with).unwrap().server_lifecycle_available);
    }
    #[test]fn framework_selection_requires_current_verified_native_session(){
        let mut auth=DesktopAuth::new().unwrap();
        assert!(matches!(auth.get_server_framework_runs("research"),Err(AuthError::NotSignedIn)));
        assert!(matches!(auth.get_server_framework_runs("research?x=1"),Err(AuthError::Invalid)));
    }
    #[test]fn capability_and_resume_hint_are_not_authentication_and_do_no_creation(){
        let mut auth=DesktopAuth::new().unwrap();
        assert!(!auth.session_vault_supported());assert!(!auth.saved_resume_available());
        let mut random=[0u8;12];getrandom::fill(&mut random).unwrap();
        let root=std::env::temp_dir().canonicalize().unwrap().join(format!("pidailey-native-restore-hint-{}",URL_SAFE_NO_PAD.encode(random)));
        let marker=root.join(desktop_session_vault::MARKER_NAME);
        auth.configure_session_vault(&marker).unwrap();
        assert_eq!(auth.session_vault_supported(),desktop_session_vault::adapter_supported());
        assert!(!auth.saved_resume_available());assert!(!root.exists());
        assert!(auth.snapshot().is_none());assert!(auth.verified_generation().is_none());
    }
    #[test]fn saved_status_must_match_live_identity_revision_and_exact_expiry(){
        let now=current_unix().unwrap();
        let account_id=URL_SAFE_NO_PAD.encode([1u8;16]);
        let saved=SavedSession{bearer:Zeroizing::new(URL_SAFE_NO_PAD.encode([2u8;32])),
            account_id:account_id.clone(),revision:7,expires_at:now+300};
        let reply=|id:String,revision:u64,expires_at:u64,access:&str|StatusReply{
            account:AccountSnapshot{account_id:id,email:"person@example.test".into(),status:"approved".into(),access:access.into(),revision},
            expires_in:300,expires_at,server_lifecycle_available:false};
        assert!(validate_saved_status(&saved,reply(account_id.clone(),7,now+300,"read_only")).unwrap().has_workspace_access());
        assert!(validate_saved_status(&saved,reply(account_id.clone(),8,now+300,"full")).is_err());
        assert!(validate_saved_status(&saved,reply(URL_SAFE_NO_PAD.encode([3u8;16]),7,now+300,"full")).is_err());
        assert!(validate_saved_status(&saved,reply(account_id.clone(),7,now+301,"full")).is_err());
        // Local role is never saved. A live authoritative None is not promoted.
        assert!(!validate_saved_status(&saved,reply(account_id,7,now+300,"none")).unwrap().has_workspace_access());
    }
    #[test]fn canonical_account_requires_approved_grant(){
        let mut a=AccountSnapshot{account_id:URL_SAFE_NO_PAD.encode([1u8;16]),email:"person@example.test".into(),status:"pending".into(),access:"none".into(),revision:1};
        assert!(a.valid());assert!(!a.has_workspace_access());a.status="approved".into();a.access="read_only".into();assert!(a.valid());assert!(a.has_workspace_access());a.revision=0;assert!(!a.valid())
    }
}
