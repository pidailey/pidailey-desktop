//! Closed native Server lifecycle input and response contracts. No URL, actor,
//! token, provider, source-head or instance selection from the renderer.
use serde::{Deserialize,Serialize};
use serde_json::{json,Value};
use std::time::{Duration,Instant};
use zeroize::Zeroizing;
use std::sync::atomic::{AtomicU64,Ordering};
/// Window event callbacks must never wait for the native authentication
/// mutex (it can be held during HTTPS or an OS consent dialog). A permanent
/// monotonic epoch invalidates old reviews even when immediate cleanup races.
pub struct VisibilityFence(AtomicU64);
impl Default for VisibilityFence {fn default()->Self{Self(AtomicU64::new(1))}}
impl VisibilityFence {
 pub fn capture(&self)->Option<u64>{let value=self.0.load(Ordering::Acquire);(value!=u64::MAX).then_some(value)}
 pub fn matches(&self,epoch:u64)->bool{self.capture()==Some(epoch)}
 pub fn invalidate(&self){let _=self.0.fetch_update(Ordering::AcqRel,Ordering::Acquire,|v|v.checked_add(1));}
}


#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all="kebab-case")]
pub enum Pipeline {Video,Builder,Software,Research,Projects,Orchestration,DataAnalysis,Security,Design,Marketing,Documents,GameDevelopment,Support,Audio,Education,#[serde(rename="e-commerce")] ECommerce}
impl Pipeline {fn id(self)->&'static str{match self{Self::Video=>"video",Self::Builder=>"builder",Self::Software=>"software",Self::Research=>"research",Self::Projects=>"projects",Self::Orchestration=>"orchestration",Self::DataAnalysis=>"data-analysis",Self::Security=>"security",Self::Design=>"design",Self::Marketing=>"marketing",Self::Documents=>"documents",Self::GameDevelopment=>"game-development",Self::Support=>"support",Self::Audio=>"audio",Self::Education=>"education",Self::ECommerce=>"e-commerce"}}}
#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all="lowercase")]
pub enum Action{Create,Delete}
impl Action {fn quote(self)->&'static str{match self{Self::Create=>"Create",Self::Delete=>"Delete"}}}
#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all="lowercase")]
pub enum Format{Short,Video,Clip}
#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all="lowercase")]
pub enum Direction{Original,Reference}
#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all="lowercase")]
pub enum Route{Topic,Reference}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GenericInputs {brief:String,constraints:String,#[serde(rename="shopify-store",skip_serializing_if="Option::is_none")] shopify_store:Option<String>}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Effort {mode:EffortMode,level:EffortLevel}
#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all="lowercase")]
enum EffortMode{Effort}
#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all="lowercase")]
enum EffortLevel{Low,Medium,High}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Intent {
 pub action:Action,pub pipeline:Pipeline,pub run:String,
 #[serde(skip_serializing_if="Option::is_none")] format:Option<Format>,
 #[serde(skip_serializing_if="Option::is_none")] topic:Option<String>,
 #[serde(skip_serializing_if="Option::is_none")] brief:Option<String>,
 #[serde(skip_serializing_if="Option::is_none")] reference:Option<String>,
 #[serde(skip_serializing_if="Option::is_none")] route:Option<Route>,
 #[serde(skip_serializing_if="Option::is_none")] minutes:Option<u8>,
 #[serde(skip_serializing_if="Option::is_none")] direction:Option<Direction>,
 #[serde(skip_serializing_if="Option::is_none")] visual_quality:Option<Effort>,
 #[serde(skip_serializing_if="Option::is_none")] objective:Option<String>,
 #[serde(skip_serializing_if="Option::is_none")] inputs:Option<GenericInputs>,
}
fn text(s:&str,nonblank:bool)->bool{s.len()<=12000&&!s.contains('\0')&&(!nonblank||!s.trim().is_empty())}
fn run_id(p:Pipeline,s:&str)->bool{
 let b=s.as_bytes();let video=p==Pipeline::Video;
 !b.is_empty()&&b.len()<=(if video{100}else{64})&&!matches!(s,"constructor"|"prototype"|"__proto__")
 &&(!video||!s.starts_with("draft-"))&&b.first().is_some_and(|c|if video{c.is_ascii_alphanumeric()}else{c.is_ascii_lowercase()||c.is_ascii_digit()})
 &&b.iter().all(|c|if video{c.is_ascii_alphanumeric()||matches!(*c,b'_'|b'-')}else{c.is_ascii_lowercase()||c.is_ascii_digit()||*c==b'-'})
}
fn youtube(s:&str)->bool{
 if s.len()>2048||s.trim()!=s{return false}
 let Ok(u)=reqwest::Url::parse(s) else{return false};
 if u.scheme()!="https"||!u.username().is_empty()||u.password().is_some()||u.port().is_some()||u.fragment().is_some(){return false}
 let id=match u.host_str(){
  Some("youtu.be")=>Some(u.path().trim_matches('/').to_owned()),
  Some("youtube.com"|"www.youtube.com"|"m.youtube.com")=>{
   if u.path()=="/watch"{let mut q=u.query_pairs().filter(|(k,_)|k=="v");let first=q.next().map(|(_,v)|v.into_owned());if q.next().is_some(){return false}first}
   else{let mut pieces=u.path().trim_start_matches('/').split('/');if !matches!(pieces.next(),Some("shorts"|"live")){return false}let id=pieces.next().map(str::to_owned);if pieces.next().is_some(){return false}id}
  }
  _=>None,
 };
 id.is_some_and(|v|v.len()==11&&v.bytes().all(|c|c.is_ascii_alphanumeric()||matches!(c,b'_'|b'-')))
}
impl Intent {
 pub fn quote(&self)->String{format!("{} {}/{}",self.action.quote(),self.pipeline.id(),self.run)}
 pub fn valid(&self)->bool{
  if !run_id(self.pipeline,&self.run){return false}
  let no_video=self.format.is_none()&&self.topic.is_none()&&self.brief.is_none()&&self.reference.is_none()&&self.route.is_none()&&self.minutes.is_none()&&self.direction.is_none()&&self.visual_quality.is_none();
  let no_generic=self.objective.is_none()&&self.inputs.is_none();
  if self.action==Action::Delete{return no_video&&no_generic}
  if self.pipeline!=Pipeline::Video{
   return no_video&&self.objective.as_deref().is_some_and(|v|text(v,true))&&self.inputs.as_ref().is_some_and(|i|text(&i.brief,true)&&text(&i.constraints,true)&&i.shopify_store.as_deref().is_none_or(|v|self.pipeline==Pipeline::ECommerce&&text(v,false)))
  }
  let Some(format)=self.format else{return false};let Some(topic)=self.topic.as_deref() else{return false};let Some(brief)=self.brief.as_deref() else{return false};
  let reference=self.reference.as_deref();
  no_generic&&text(topic,reference.is_none())&&text(brief,false)&&reference.is_none_or(youtube)
   &&(format!=Format::Short||reference.is_none()||topic.trim().is_empty())
   &&self.route.is_none_or(|v|format==Format::Video&&v==(if reference.is_some(){Route::Reference}else{Route::Topic}))
   &&self.minutes.is_none_or(|v|format==Format::Video&&(1..=25).contains(&v))
   &&self.direction.is_none_or(|v|format!=Format::Clip&&v==(if reference.is_some(){Direction::Reference}else{Direction::Original}))
   &&(format!=Format::Clip||self.visual_quality.is_none())
 }
}
fn hex(s:&str,n:usize)->bool{s.len()==n&&s.bytes().all(|b|b.is_ascii_digit()||matches!(b,b'a'..=b'f'))}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Review {action:Action,pipeline:Pipeline,run:String,expected_head:String,expected_revision:u64,creation_instance:Option<String>}
impl Review {fn matches(&self,i:&Intent)->bool{self.action==i.action&&self.pipeline==i.pipeline&&self.run==i.run&&hex(&self.expected_head,40)&&match i.action{Action::Create=>self.expected_revision==0&&self.creation_instance.is_none(),Action::Delete=>self.expected_revision>0&&self.expected_revision<=9_007_199_254_740_991&&self.creation_instance.as_deref().is_some_and(|s|hex(s,32))}}}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrepareReply {schema:u8,review:Review,expires_at:u64,quote:String,confirmation:String,execution_authorized:bool}
#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
pub struct ConfirmRequest {pub review_id:String,pub quote:String,pub confirmed:bool,pub public_safe:bool}
#[derive(Deserialize,Serialize)]
#[serde(deny_unknown_fields)]
pub struct CommitReply {schema:u8,action:Action,pipeline:Pipeline,run:String,creation_instance:String,revision:u64,source_head:String,publication:String,execution_authorized:bool,drive_pending:bool}
pub struct Pending {
 id:String,intent:Intent,review:Review,quote:String,expires_at:u64,confirmation:Zeroizing<String>,deadline:Instant,
 account_id:String,revision:u64,generation:u64,visibility_epoch:u64,
}
impl Pending {
 pub fn new(id:String,intent:Intent,reply:PrepareReply,now:u64,account_id:String,revision:u64,generation:u64,visibility_epoch:u64)->Option<Self>{
  let proof=Zeroizing::new(reply.confirmation);let seconds=reply.expires_at.checked_sub(now)?;
  if reply.schema!=1||reply.execution_authorized||!reply.review.matches(&intent)||!hex(&proof,64)||reply.quote!=intent.quote()||seconds==0||seconds>150{return None}
  Some(Self{id,intent,review:reply.review,quote:reply.quote,expires_at:reply.expires_at,confirmation:proof,deadline:Instant::now()+Duration::from_secs(seconds.min(120)),account_id,revision,generation,visibility_epoch})
 }
 pub fn valid_authority(&self,id:&str,revision:u64,generation:u64,now:u64)->bool{self.account_id==id&&self.revision==revision&&self.generation==generation&&self.expires_at>now&&self.deadline>Instant::now()}
 pub fn matches_visibility(&self,fence:&VisibilityFence,epoch:u64)->bool{self.visibility_epoch==epoch&&fence.matches(epoch)}
 pub fn matches_id(&self,id:&str)->bool{self.id==id}
 pub fn view(&self)->Value{json!({"schema":1,"reviewId":self.id,"review":self.review,"intent":self.intent,"quote":self.quote,"expiresIn":self.deadline.saturating_duration_since(Instant::now()).as_secs().saturating_add(1).min(120),"executionAuthorized":false})}
 pub fn confirmed_body(&self,r:&ConfirmRequest)->Option<Value>{if !r.confirmed||!r.public_safe||r.quote!=self.quote||r.review_id!=self.id{return None}Some(json!({"intent":self.intent,"review":self.review,"expires_at":self.expires_at,"confirmation":self.confirmation.as_str(),"quote":self.quote,"confirmed":true,"public_safe":true}))}
 pub fn validate_commit(&self,b:&CommitReply)->bool{
  b.schema==1&&b.action==self.intent.action&&b.pipeline==self.intent.pipeline&&b.run==self.intent.run&&hex(&b.creation_instance,32)&&hex(&b.source_head,40)&&b.source_head!=self.review.expected_head&&b.publication=="committed"&&!b.execution_authorized
  &&match b.action{Action::Create=>b.revision==1,Action::Delete=>Some(b.creation_instance.as_str())==self.review.creation_instance.as_deref()&&b.revision==self.review.expected_revision}
 }
}
#[cfg(test)]mod tests{use super::*;
 #[test]fn exact_typed_inputs_and_safe_reference(){
  let good=json!({"action":"create","pipeline":"video","run":"native_test","format":"short","topic":"","brief":"brief","reference":"https://youtu.be/ABCDEFGHIJK","direction":"reference"});
  let valid=|v|serde_json::from_value::<Intent>(v).is_ok_and(|i|i.valid());assert!(valid(good.clone()));
  for bad in ["https://evil.test/ABCDEFGHIJK","https://youtube.com.evil.test/watch?v=ABCDEFGHIJK","https://youtube.com/watch?v=ABCDEFGHIJK&v=ZZZZZZZZZZZ","https://youtube.com/watch?v=short"]{let mut x=good.clone();x["reference"]=json!(bad);assert!(!valid(x));}
  let mut x=good.clone();x["actor"]=json!("fake");assert!(!valid(x));let mut x=good.clone();x["topic"]=json!("other");assert!(!valid(x));
  assert!(valid(json!({"action":"create","pipeline":"e-commerce","run":"demo","objective":"Objective","inputs":{"brief":"brief","constraints":"constraints","shopify-store":"public"}})));
  assert!(!valid(json!({"action":"create","pipeline":"research","run":"demo","objective":"Objective","inputs":{"brief":"brief","constraints":"constraints","shopify-store":"wrong"}})));
  assert!(!valid(json!({"action":"delete","pipeline":"research","run":"demo","expected_head":"fake"})));
 }
 #[test]fn review_bound_confirmation_and_commit(){
  let i:Intent=serde_json::from_value(json!({"action":"delete","pipeline":"research","run":"demo"})).unwrap();let reply:PrepareReply=serde_json::from_value(json!({"schema":1,"review":{"action":"delete","pipeline":"research","run":"demo","expected_head":"a".repeat(40),"expected_revision":3,"creation_instance":"b".repeat(32)},"expires_at":220,"quote":"Delete research/demo","confirmation":"c".repeat(64),"execution_authorized":false})).unwrap();
  let p=Pending::new("review".into(),i,reply,100,"account".into(),5,2,1).unwrap();assert!(p.valid_authority("account",5,2,101));assert!(!p.valid_authority("account",6,2,101));assert!(!p.valid_authority("account",5,2,220));assert!(!p.view().to_string().contains(&"c".repeat(64)));
  let fence=VisibilityFence::default();let old=fence.capture().unwrap();assert!(p.matches_visibility(&fence,old));fence.invalidate();assert!(!p.matches_visibility(&fence,old));assert!(!p.matches_visibility(&fence,fence.capture().unwrap()));
  let request=ConfirmRequest{review_id:"review".into(),quote:"Delete research/demo".into(),confirmed:true,public_safe:true};assert!(p.confirmed_body(&request).is_some());let mut bad=request;bad.quote="Delete other/demo".into();assert!(p.confirmed_body(&bad).is_none());
  let commit:CommitReply=serde_json::from_value(json!({"schema":1,"action":"delete","pipeline":"research","run":"demo","creation_instance":"b".repeat(32),"revision":3,"source_head":"d".repeat(40),"publication":"committed","execution_authorized":false,"drive_pending":true})).unwrap();assert!(p.validate_commit(&commit));
 }
}
