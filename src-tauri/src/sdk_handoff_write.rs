//! Future direct-child writable Local terminal transport; Windows activation remains disabled. This is a distinct
//! protocol; the existing v1 read-only receiver cannot negotiate mutations.
//! Native host must construct the immutable grant ONLY after actual native
//! consent, with fresh canonical human Full authority. No Server fallback.
#![cfg(any(target_os="linux",target_os="windows"))]
use crate::sdk_handoff::{LocalSdkProvider,VerifiedSdkIdentity};
use base64::{Engine,engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize,Serialize};
use serde_json::{json,Value};
use std::{collections::BTreeMap,io,sync::{Arc,atomic::{AtomicBool,Ordering}},time::{Duration,Instant}};

const SESSION:Duration=Duration::from_secs(900);
const INTENT:Duration=Duration::from_secs(45);
const MAX_REV:u64=2_147_483_647;
pub(crate) fn denied()->io::Error{io::Error::new(io::ErrorKind::PermissionDenied,"Local write session unavailable. Inspect current run before retrying.")}
fn id(value:&str)->bool{
    value.strip_prefix("local-").is_some_and(|s|(1..=55).contains(&s.len())&&s.as_bytes()[0].is_ascii_alphanumeric()
        &&s.bytes().all(|b|b.is_ascii_lowercase()||b.is_ascii_digit()||b==b'-'||b==b'_'))
}
fn exact_hex(s:&str,n:usize)->bool{s.len()==n&&s.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))}
fn label(s:&str,n:usize)->bool{!s.is_empty()&&s.trim()==s&&s.chars().count()<=n&&s.chars().all(|c|!c.is_control()&&!matches!(c,'\u{061c}'|'\u{200e}'|'\u{200f}'|'\u{2028}'..='\u{202e}'|'\u{2066}'..='\u{2069}' ))}
fn steps(graph:&str)->Option<&'static [&'static str]>{match graph{
    "short-v7"|"video-v8-reference"=>Some(&["01-reference","02-voiceover","03-production","04-upload"]),
    "video-v8-topic"=>Some(&["01-research","02-storyboard","03-voiceover","04-assembly","05-render","06-upload"]),
    "clip-v9"=>Some(&["01-autoclip","02-upload"]),_=>None}}
fn canonical_reference(s:&str)->bool{
    s.strip_prefix("https://www.youtube.com/watch?v=").is_some_and(|v|v.len()==11&&v.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'||b==b'_'))
}
fn approved(p:&VerifiedSdkIdentity)->bool{
    p.account_id.len()==22&&p.account_id.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'||b==b'_')
        &&p.account_id.as_bytes().last().is_some_and(|b|b"AQgw".contains(b))
        &&p.access=="full"&&p.status=="approved"&&(1..=9_007_199_254_740_991).contains(&p.generation)
        &&(1..=9_007_199_254_740_991).contains(&p.revision)
}
/// No Clone/Serialize; privately owned once by direct child worker. The
/// caller must create this ONLY following native human consent.
pub(crate) struct ConfirmedWriteGrant{initial:VerifiedSdkIdentity,deadline:Instant,cancel:Arc<AtomicBool>}
impl ConfirmedWriteGrant{
    pub(crate) fn from_native_consent(initial:VerifiedSdkIdentity,cancel:Arc<AtomicBool>,ttl:Duration)->io::Result<Self>{
        if !approved(&initial)||cancel.load(Ordering::Acquire)||ttl<Duration::from_secs(1){return Err(denied())}
        Ok(Self{initial,deadline:Instant::now()+ttl.min(SESSION),cancel})
    }
    pub(crate) fn initial(&self)->&VerifiedSdkIdentity{&self.initial}
    pub(crate) fn deadline(&self)->Instant{self.deadline}
    pub(crate) fn active(&self)->bool{!self.cancel.load(Ordering::Acquire)&&Instant::now()<self.deadline}
    pub(crate) fn cancel(&self){self.cancel.store(true,Ordering::Release);}
    pub(crate) fn check<P:LocalWriteProvider>(&self,provider:&mut P)->io::Result<()>{
        if !self.active(){return Err(denied())}
        let current=provider.fresh_identity().map_err(|_|denied())?;
        if current!=self.initial||!approved(&current)||!self.active(){return Err(denied())}Ok(())
    }
}
impl Drop for ConfirmedWriteGrant{fn drop(&mut self){self.cancel();}}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Assignment{stage:String,agent:String}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CreateInput{run_id:String,graph:String,title:String,run_type:String,topic:Option<String>,reference_url:Option<String>,agents:Vec<Assignment>}
#[derive(Serialize)]
pub(crate) struct CreateIntent{pub run_id:String,pub graph:String,pub title:String,pub run_type:String,pub topic:Option<String>,pub reference_url:Option<String>,pub agents:BTreeMap<String,String>}
impl CreateInput{
    fn freeze(self)->io::Result<CreateIntent>{
        let expected=steps(&self.graph).ok_or_else(denied)?;
        if !id(&self.run_id)||!label(&self.title,120)||self.agents.len()!=expected.len(){return Err(denied())}
        match self.run_type.as_str(){
            "original" if matches!(self.graph.as_str(),"short-v7"|"video-v8-topic")&&self.topic.as_deref().is_some_and(|s|label(s,400))&&self.reference_url.is_none()=>{},
            "reference" if matches!(self.graph.as_str(),"short-v7"|"video-v8-reference"|"clip-v9")&&self.topic.is_none()&&self.reference_url.as_deref().is_some_and(canonical_reference)=>{},
            _=>return Err(denied()),
        }
        let mut agents=BTreeMap::new();
        for Assignment{stage,agent} in self.agents{
            if !expected.contains(&stage.as_str())||!matches!(agent.as_str(),"chatgpt"|"gemini"|"claude"|"muse")||agents.insert(stage,agent).is_some(){return Err(denied())}
        }
        let final_agent=agents.get(expected[expected.len()-1]).ok_or_else(denied)?;
        if final_agent=="muse"||agents.get(expected[expected.len()-2])==Some(final_agent)
            ||(self.graph=="clip-v9"&&agents.get("01-autoclip").map(String::as_str)!=Some("muse")){return Err(denied())}
        Ok(CreateIntent{run_id:self.run_id,graph:self.graph,title:self.title,run_type:self.run_type,topic:self.topic,reference_url:self.reference_url,agents})
    }
}
#[derive(Serialize)]
pub(crate) struct DeleteIntent{pub run_id:String,pub graph:String,pub run_instance:String,pub expected_revision:u64}
fn deletion(run_id:&str,row:Value)->io::Result<DeleteIntent>{
    let str_field=|key:&str|row.get(key).and_then(Value::as_str).ok_or_else(denied);
    let graph=str_field("graph")?;let instance=str_field("runInstance")?;
    let revision=row.get("revision").and_then(Value::as_u64).ok_or_else(denied)?;
    if !id(run_id)||str_field("scope")?!="local_only"||str_field("mode")?!="local"||str_field("runId")?!=run_id
        ||steps(graph).is_none()||!exact_hex(instance,32)||!(1..MAX_REV).contains(&revision)
        ||row.get("canDelete").and_then(Value::as_bool)!=Some(true)
        ||row.get("cloudCompleted").and_then(Value::as_bool)!=Some(false)
        ||row.get("publicationAuthorized").and_then(Value::as_bool)!=Some(false){return Err(denied())}
    Ok(DeleteIntent{run_id:run_id.into(),graph:graph.into(),run_instance:instance.into(),expected_revision:revision})
}
/// Authoritative native bridge owns the lock, session/identity recheck and
/// exact fixed worker call. No arbitrary op/payload accepted by this trait.
pub(crate) trait LocalWriteProvider:LocalSdkProvider{
    fn writable_status(&mut self,expected:&VerifiedSdkIdentity,run_id:&str)->io::Result<Value>;
    fn create_local(&mut self,expected:&VerifiedSdkIdentity,intent:&CreateIntent)->io::Result<Value>;
    fn delete_local(&mut self,expected:&VerifiedSdkIdentity,intent:&DeleteIntent)->io::Result<Value>;
}
enum Intent{Create(CreateIntent),Delete(DeleteIntent)}
impl Intent{
    fn operation(&self)->&'static str{match self{Self::Create(_)=>"create",Self::Delete(_)=>"delete"}}
    fn run_id(&self)->&str{match self{Self::Create(c)=>&c.run_id,Self::Delete(d)=>&d.run_id}}
    fn graph(&self)->&str{match self{Self::Create(c)=>&c.graph,Self::Delete(d)=>&d.graph}}
    fn phrase(&self)->String{format!("{} {}",self.operation().to_ascii_uppercase(),self.run_id())}
    fn value(&self)->io::Result<Value>{match self{Self::Create(c)=>serde_json::to_value(c),Self::Delete(d)=>serde_json::to_value(d)}.map_err(|_|denied())}
    fn receipt(&self,v:Value)->io::Result<Value>{
        let field=|k:&str|v.get(k).and_then(Value::as_str).ok_or_else(denied);
        let instance=field("runInstance")?;let rev=v.get("revision").and_then(Value::as_u64).ok_or_else(denied)?;
        if field("scope")?!="local_only"||field("mode")?!="local"||field("runId")?!=self.run_id()||field("graph")?!=self.graph()
            ||!exact_hex(instance,32)||!(1..=MAX_REV).contains(&rev){return Err(denied())}
        let mut out=json!({"scope":"local_only","op":self.operation(),"run_id":self.run_id(),"graph":self.graph(),"run_instance":instance,"revision":rev});
        match self{
            Self::Create(c)=>{if rev!=1||field("runType")?!=c.run_type||v.get("cloudCompleted").and_then(Value::as_bool)!=Some(false)
                    ||v.get("publicationAuthorized").and_then(Value::as_bool)!=Some(false){return Err(denied())}out["publication_authorized"]=json!(false);},
            Self::Delete(d)=>{if instance!=d.run_instance||rev!=d.expected_revision+1||field("status")?!="deleted"
                    ||v.get("artifactsRetained").and_then(Value::as_bool)!=Some(true){return Err(denied())}out["artifacts_retained"]=json!(true);},
        }
        Ok(out)
    }
}
struct Pending{intent:Intent,challenge:String,deadline:Instant}
#[derive(Default)]
pub(crate) struct IntentState{pending:Option<Pending>}
impl IntentState{
    fn prepare(&mut self,intent:Intent,grant:&ConfirmedWriteGrant)->io::Result<Value>{
        self.pending=None;if !grant.active(){return Err(denied())}
        let mut random=[0u8;24];getrandom::fill(&mut random).map_err(|_|denied())?;
        let deadline=(Instant::now()+INTENT).min(grant.deadline());
        let challenge=URL_SAFE_NO_PAD.encode(random);let pending=Pending{intent,challenge,deadline};
        let remaining=deadline.saturating_duration_since(Instant::now()).as_secs().saturating_add(1).min(45);
        let view=json!({"scope":"local_write","intent":pending.intent.operation(),"details":pending.intent.value()?,"challenge":pending.challenge,"confirmation":pending.intent.phrase(),"expires_in":remaining});
        self.pending=Some(pending);Ok(view)
    }
    pub(crate) fn prepare_create<P:LocalWriteProvider>(&mut self,input:CreateInput,g:&ConfirmedWriteGrant,p:&mut P)->io::Result<Value>{
        self.pending=None;g.check(p)?;self.prepare(Intent::Create(input.freeze()?),g)
    }
    pub(crate) fn prepare_delete<P:LocalWriteProvider>(&mut self,run_id:&str,g:&ConfirmedWriteGrant,p:&mut P)->io::Result<Value>{
        self.pending=None;g.check(p)?;if !id(run_id){return Err(denied())}
        let row=p.writable_status(g.initial(),run_id).map_err(|_|denied())?;let intent=deletion(run_id,row)?;
        g.check(p)?;self.prepare(Intent::Delete(intent),g)
    }
    pub(crate) fn cancel(&mut self){self.pending=None;}
    pub(crate) fn commit<P:LocalWriteProvider>(&mut self,challenge:&str,phrase:&str,g:&ConfirmedWriteGrant,p:&mut P)->io::Result<Value>{
        // Take first: even malformed/denied/ambiguous attempt consumes grant.
        let pending=self.pending.take().ok_or_else(denied)?;
        if Instant::now()>=pending.deadline||challenge!=pending.challenge||phrase!=pending.intent.phrase(){return Err(denied())}
        g.check(p)?;
        let result=match &pending.intent{Intent::Create(c)=>p.create_local(g.initial(),c),Intent::Delete(d)=>p.delete_local(g.initial(),d)};
        // Any error may mean commit outcome is unconfirmed. Caller closes
        // channel; never retry, never return raw worker error.
        let result=result.map_err(|_|denied())?;
        let receipt=pending.intent.receipt(result)?;g.check(p)?;Ok(receipt)
    }
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn deny_invalid_delete_binding(){let row=json!({"scope":"local_only","mode":"local","runId":"local-a","graph":"clip-v9","runInstance":"a".repeat(32),"revision":1,"canDelete":true,"cloudCompleted":false,"publicationAuthorized":false});assert!(deletion("local-a",row.clone()).is_ok());assert!(deletion("local-b",row.clone()).is_err());let mut v=row;v["canDelete"]=json!(false);assert!(deletion("local-a",v).is_err());}
    #[test]fn exact_create_assignments(){
        let valid=r#"{"run_id":"local-x","graph":"clip-v9","title":"Fixture","run_type":"reference","topic":null,"reference_url":"https://www.youtube.com/watch?v=abcDEF12345","agents":[{"stage":"01-autoclip","agent":"muse"},{"stage":"02-upload","agent":"claude"}]}"#;
        assert!(serde_json::from_str::<CreateInput>(valid).unwrap().freeze().is_ok());
        for v in [valid.replace("claude","muse"),valid.replace("02-upload","01-autoclip"),valid.replace("https://www.youtube.com/watch?v=","https://else.test/"),valid.replace("\"run_id\":","\"actor\":\"owner\",\"run_id\":")]{assert!(serde_json::from_str::<CreateInput>(&v).map_or(true,|x|x.freeze().is_err()));}
    }
}


/// One pending native consent or active child per Bridge. Cancelling auth or
/// closing the window invalidates this generation immediately.
#[derive(Clone,Default)]
pub(crate) struct WriteSessionState{inner:Arc<std::sync::Mutex<Option<Arc<AtomicBool>>>>}
pub(crate) struct Reservation{cancel:Arc<AtomicBool>,transferred:bool}
impl WriteSessionState{
    pub(crate) fn available(&self)->bool{self.inner.lock().map(|s|s.as_ref().is_none_or(|c|c.load(Ordering::Acquire))).unwrap_or(false)}
    pub(crate) fn reserve(&self)->io::Result<Reservation>{
        let mut s=self.inner.lock().map_err(|_|denied())?;
        if s.as_ref().is_some_and(|c|!c.load(Ordering::Acquire)){return Err(denied())}
        let cancel=Arc::new(AtomicBool::new(false));*s=Some(cancel.clone());
        Ok(Reservation{cancel,transferred:false})
    }
    pub(crate) fn cancel(&self){if let Ok(s)=self.inner.lock(){if let Some(c)=s.as_ref(){c.store(true,Ordering::Release);}}}
}
impl Reservation{
    pub(crate) fn token(&self)->Arc<AtomicBool>{self.cancel.clone()}
    pub(crate) fn transfer(mut self,initial:VerifiedSdkIdentity,ttl:Duration)->io::Result<ConfirmedWriteGrant>{
        let grant=ConfirmedWriteGrant::from_native_consent(initial,self.cancel.clone(),ttl)?;
        self.transferred=true;Ok(grant)
    }
}
impl Drop for Reservation{fn drop(&mut self){if !self.transferred{self.cancel.store(true,Ordering::Release);}}}

#[derive(Deserialize)]
#[serde(tag="op",rename_all="snake_case",deny_unknown_fields)]
pub(crate) enum WriteRequest{
    Hello{v:u8,seq:u32,pid:u32},
    Identity{v:u8,seq:u32},
    List{v:u8,seq:u32},
    Status{v:u8,seq:u32,run_id:String},
    PrepareCreate{v:u8,seq:u32,request:CreateInput},
    PrepareDelete{v:u8,seq:u32,run_id:String},
    CommitIntent{v:u8,seq:u32,challenge:String,confirmation:String},
    Cancel{v:u8,seq:u32},
    Quit{v:u8,seq:u32},
}
impl WriteRequest{
    pub(crate) fn envelope(&self)->(u8,u32){match self{
        Self::Hello{v,seq,..}|Self::Identity{v,seq}|Self::List{v,seq}|Self::Status{v,seq,..}|Self::PrepareCreate{v,seq,..}
        |Self::PrepareDelete{v,seq,..}|Self::CommitIntent{v,seq,..}|Self::Cancel{v,seq}|Self::Quit{v,seq}=>(*v,*seq),
    }}
}
