//! Narrow read-only projection of existing authenticated Portal /api/workspace.
//! Exact reviewed public auth.js blob 9e2bf240238426ee361783ce3b3959fe767cef89.
//! This is not a generic JSON proxy, permission authority, assignment-plan
//! editor, provider action or complete legacy workspaceData object.
//! Only bounded Home/Runs and current stage-assignment facts escape; raw
//! account identity, credentials, full style controls, and unknown records do
//! not. Existing server auth/roles remain canonical. Cloud snapshot rows are
//! not local draft records or permission to synchronize/dispatch.
use super::Access;
use serde::{Deserialize,Serialize};
use std::collections::BTreeSet;
use time::{OffsetDateTime,format_description::well_known::Rfc3339};
const MAX_RUNS:usize=100;
const MAX_REVISION:u64=9_007_199_254_740_991;
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
enum Format{Short,Video,Clip}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
enum Route{Topic,Reference}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
enum Agent{#[serde(rename="ChatGPT")]ChatGpt,Gemini,Claude,Muse,Unassigned}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
enum State{Pending,Claimed,Done,Blocked}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
enum AssignmentMode{ManualExternal}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
enum DraftHandoff{Registered,Missing,NotRequired}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
enum EffortLevel{Low,Medium,High}
#[derive(Deserialize)]
#[serde(tag="mode",rename_all="snake_case",deny_unknown_fields)]
enum VisualWire{
    Effort{level:EffortLevel},
    SavedStyle{style_id:String,style_sha256:String,controls:serde::de::IgnoredAny},
}
#[derive(Debug,PartialEq,Eq,Serialize)]
#[serde(tag="mode",rename_all="snake_case")]
enum VisualSummary{Effort{level:EffortLevel},SavedStyle}
#[derive(Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Step{
    id:String,
    state:State,
    required_agent:Agent,
    deps:Vec<String>,
    #[serde(skip_serializing_if="Option::is_none")]
    agent:Option<Agent>,
    #[serde(skip_serializing_if="Option::is_none")]
    assignment_mode:Option<AssignmentMode>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RunWire{
    name:String,
    format:Format,
    version:u8,
    route:Option<Route>,
    revision:Option<u64>,
    visual_quality:Option<VisualWire>,
    visual_style_eligible:Option<bool>,
    draft_handoff:Option<DraftHandoff>,
    steps:Vec<Step>,
}
#[derive(Debug,PartialEq,Eq,Serialize)]
pub(super) struct RunProjection{
    name:String,
    format:Format,
    version:u8,
    #[serde(skip_serializing_if="Option::is_none")]
    route:Option<Route>,
    #[serde(skip_serializing_if="Option::is_none")]
    revision:Option<u64>,
    #[serde(skip_serializing_if="Option::is_none")]
    visual_quality:Option<VisualSummary>,
    #[serde(skip_serializing_if="Option::is_none")]
    visual_style_eligible:Option<bool>,
    #[serde(skip_serializing_if="Option::is_none")]
    draft_handoff:Option<DraftHandoff>,
    steps:Vec<Step>,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
enum FreshSource{Native,Webhook,Coordinator,Action}
#[derive(Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Freshness{
    #[serde(rename="observedAt")]
    observed_at:Option<String>,
    source:Option<FreshSource>,
    #[serde(skip_serializing_if="Option::is_none")]
    source_head:Option<String>,
    pending:bool,
    #[serde(rename="cooldownUntil")]
    cooldown_until:Option<String>,
    stale:bool,
}
#[derive(Deserialize)]
#[serde(rename_all="snake_case")]
enum WireAccess{None,ReadOnly,Full}
#[derive(Deserialize)]
#[serde(rename_all="snake_case")]
enum AccountStatus{Pending,Approved}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkspaceWire<'a>{
    status:AccountStatus,
    email:&'a str,
    access:WireAccess,
    can_admin_users:bool,
    runs:Vec<RunWire>,
    #[serde(rename="runFreshness")]
    run_freshness:Option<Freshness>,
}
pub(super) struct WorkspaceProjection{
    pub(super) approved:bool,
    pub(super) access:Access,
    pub(super) can_admin_users:bool,
    pub(super) runs:Vec<RunProjection>,
    pub(super) freshness:Option<Freshness>,
}
const SHORT:&[(&str,Agent)]=&[
    ("01-reference",Agent::ChatGpt),("02-voiceover",Agent::Gemini),
    ("03-production",Agent::ChatGpt),("04-upload",Agent::Claude),
];
const TOPIC:&[(&str,Agent)]=&[
    ("01-research",Agent::Gemini),("02-storyboard",Agent::ChatGpt),
    ("03-voiceover",Agent::Gemini),("04-assembly",Agent::ChatGpt),
    ("05-render",Agent::ChatGpt),("06-upload",Agent::Claude),
];
const CLIP:&[(&str,Agent)]=&[("01-autoclip",Agent::Muse),("02-upload",Agent::Claude)];
fn graph(r:&RunWire)->Option<&'static[(&'static str,Agent)]>{
    match (r.version,r.format,r.route){
        (7,Format::Short,None)|(8,Format::Video,Some(Route::Reference))=>Some(SHORT),
        (8,Format::Video,Some(Route::Topic))=>Some(TOPIC),
        (9,Format::Clip,None)=>Some(CLIP),
        _=>None,
    }
}
fn lower_hex(value:&str,n:usize)->bool{
    value.len()==n&&value.bytes().all(|b|b.is_ascii_digit()||matches!(b,b'a'..=b'f'))
}
fn nonzero_hex(value:&str,n:usize)->bool{
    lower_hex(value,n)&&value.bytes().any(|b|b!=b'0')
}
fn name_valid(name:&str)->bool{
    (1..=100).contains(&name.len())
        && name.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'-'|b'_'))
}
fn run_projection(r:RunWire)->Option<RunProjection>{
    if !name_valid(&r.name)||r.revision.is_some_and(|n|!(1..=MAX_REVISION).contains(&n)){return None;}
    let graph=graph(&r)?;
    if r.steps.len()!=graph.len(){return None;}
    let mut seen=BTreeSet::new();
    for s in &r.steps{
        let index=graph.iter().position(|(id,_)|*id==s.id.as_str())?;
        if !seen.insert(s.id.as_str())||s.required_agent!=graph[index].1{return None;}
        if index==0{
            if !s.deps.is_empty(){return None;}
        }else if s.deps.len()!=1||s.deps[0]!=graph[index-1].0{return None;}
        match (s.agent,s.assignment_mode){
            (Some(Agent::Unassigned)|None,None)=>{},
            (Some(a),None)if a==s.required_agent=>{},
            (Some(Agent::ChatGpt|Agent::Gemini|Agent::Claude|Agent::Muse),Some(AssignmentMode::ManualExternal))=>{},
            _=>return None,
        }
    }
    drop(seen);
    let visual_quality=match r.visual_quality{
        Some(VisualWire::Effort{level})=>Some(VisualSummary::Effort{level}),
        Some(VisualWire::SavedStyle{style_id,style_sha256,controls:_})
            if r.format!=Format::Clip&&nonzero_hex(&style_id,32)&&nonzero_hex(&style_sha256,64)
                =>Some(VisualSummary::SavedStyle),
        Some(_)=>return None,
        None=>None,
    };
    if let Some(eligible)=r.visual_style_eligible{
        if !eligible||!(r.format==Format::Short||r.format==Format::Video&&r.route==Some(Route::Reference))
            ||!r.steps.iter().any(|s|s.id=="01-reference"&&s.state==State::Done){return None;}
    }
    if let Some(handoff)=r.draft_handoff{
        if r.format==Format::Clip&&handoff!=DraftHandoff::NotRequired{return None;}
        if handoff==DraftHandoff::Registered{
            let producer=if r.format==Format::Video&&r.route==Some(Route::Topic){"02-storyboard"}else{"01-reference"};
            if !r.steps.iter().any(|s|s.id==producer&&matches!(s.state,State::Claimed|State::Blocked|State::Done)){return None;}
        }
    }
    Some(RunProjection{name:r.name,format:r.format,version:r.version,route:r.route,
        revision:r.revision,visual_quality,visual_style_eligible:r.visual_style_eligible,
        draft_handoff:r.draft_handoff,steps:r.steps})
}
fn timestamp_valid(stamp:&str)->bool{
    stamp.len()<=32&&stamp.ends_with('Z')&&OffsetDateTime::parse(stamp,&Rfc3339).is_ok()
}
impl Freshness{
    fn valid(&self)->bool{
        self.observed_at.as_deref().is_none_or(timestamp_valid)
            && self.cooldown_until.as_deref().is_none_or(timestamp_valid)
            && self.source_head.as_deref().is_none_or(|v|lower_hex(v,40))
            && (self.observed_at.is_some()||self.stale)
    }
}
pub(super) fn project_workspace(body:&[u8],expected_account:&str)->Option<WorkspaceProjection>{
    if body.len()>super::super::MAX_RESPONSE{return None;}
    let w:WorkspaceWire=serde_json::from_slice(body).ok()?;
    if w.email!=expected_account||w.runs.len()>MAX_RUNS{return None;}
    let approved=matches!(w.status,AccountStatus::Approved);
    let access=match w.access{WireAccess::None=>Access::None,WireAccess::ReadOnly=>Access::ReadOnly,WireAccess::Full=>Access::Full};
    if !approved&&access!=Access::None||w.can_admin_users&&(!approved||access!=Access::Full){return None;}
    if access==Access::None{
        if !w.runs.is_empty()||w.run_freshness.is_some()||w.can_admin_users{return None;}
    }else if !w.run_freshness.as_ref().is_some_and(Freshness::valid){return None;}
    let mut runs=Vec::with_capacity(w.runs.len());let mut seen=BTreeSet::new();
    for run in w.runs{
        let projected=run_projection(run)?;
        if !seen.insert(projected.name.clone()){return None;}
        runs.push(projected);
    }
    Some(WorkspaceProjection{approved,access,can_admin_users:w.can_admin_users,runs,freshness:w.run_freshness})
}

#[cfg(test)]
mod tests{
    use super::*;
    use serde_json::{json,Value};
    fn run(name:&str,format:&str,version:u8,route:Option<&str>,graph:&[(&str,Agent)])->Value{
        let steps:Vec<_>=graph.iter().enumerate().map(|(i,(id,a))|json!({
            "id":id,"state":if i==0{"done"}else{"pending"},"required_agent":a,
            "agent":a,"deps":if i==0{vec![]}else{vec![graph[i-1].0]}
        })).collect();
        let mut r=json!({"name":name,"format":format,"version":version,"revision":2,"steps":steps});
        if let Some(route)=route{r["route"]=json!(route);}
        r
    }
    fn workspace(runs:Vec<Value>)->Value{
        json!({"status":"approved","email":"fixture@example.test","access":"full","can_admin_users":false,
        "runs":runs,"runFreshness":{"observedAt":"2026-12-20T01:02:03.000Z","source":"native","source_head":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","pending":false,"cooldownUntil":null,"stale":false}})
    }
    fn project(v:&Value)->Option<WorkspaceProjection>{project_workspace(&serde_json::to_vec(v).unwrap(),"fixture@example.test")}
    #[test]fn all_canonical_video_graphs_and_assignment_facts_are_preserved(){
        let mut short=run("short-fixture","short",7,None,SHORT);
        short["steps"][1]["agent"]=json!("Claude");short["steps"][1]["assignment_mode"]=json!("manual_external");
        short["draft_handoff"]=json!("registered");short["visual_style_eligible"]=json!(true);
        short["visual_quality"]=json!({"mode":"effort","level":"high"});
        let v=workspace(vec![short,run("topic-fixture","video",8,Some("topic"),TOPIC),
            run("reference-fixture","video",8,Some("reference"),SHORT),run("clip-fixture","clip",9,None,CLIP)]);
        let p=project(&v).unwrap();assert!(p.approved&&p.access==Access::Full);
        let rows=serde_json::to_value(&p.runs).unwrap();assert_eq!(p.runs.len(),4);
        assert_eq!(rows[0]["steps"][1]["agent"],"Claude");
        assert_eq!(rows[0]["steps"][1]["assignment_mode"],"manual_external");
        assert_eq!(rows[0]["steps"][0]["state"],"done");
        assert_eq!(rows[1]["steps"].as_array().unwrap().len(),6);
        assert_eq!(rows[2]["steps"].as_array().unwrap().len(),4);
        assert_eq!(rows[3]["steps"].as_array().unwrap().len(),2);
        assert_eq!(serde_json::to_value(p.freshness).unwrap(),v["runFreshness"]);
        assert!(!rows.to_string().contains("fixture@example.test"));
    }
    #[test]fn no_access_and_account_mismatch_fail_closed(){
        let v=json!({"status":"pending","email":"fixture@example.test","access":"none","can_admin_users":false,"runs":[]});
        let p=project(&v).unwrap();assert!(!p.approved&&p.access==Access::None&&p.runs.is_empty());
        assert!(project_workspace(&serde_json::to_vec(&v).unwrap(),"other@example.test").is_none());
        let mut bad=v.clone();bad["runs"]=json!([run("leak","short",7,None,SHORT)]);assert!(project(&bad).is_none());
        let mut bad=v.clone();bad["access"]=json!("full");assert!(project(&bad).is_none());
        let mut bad=workspace(vec![]);bad["access"]=json!("read_only");bad["can_admin_users"]=json!(true);assert!(project(&bad).is_none());
    }
    #[test]fn malformed_graph_or_role_cannot_be_rendered(){
        let mut r=run("bad","short",7,None,SHORT);r["steps"][1]["deps"]=json!(["01-other"]);assert!(project(&workspace(vec![r])).is_none());
        let mut r=run("bad","short",7,None,SHORT);r["steps"][1]["agent"]=json!("Claude");assert!(project(&workspace(vec![r])).is_none());
        let mut r=run("bad","short",7,None,SHORT);r["steps"][0]["state"]=json!("completed");assert!(project(&workspace(vec![r])).is_none());
        let root=run("duplicate","short",7,None,SHORT);assert!(project(&workspace(vec![root.clone(),root])).is_none());
    }
    #[test]fn hidden_metadata_does_not_escape_and_unknown_fields_reject(){
        let mut r=run("style","short",7,None,SHORT);
        r["visual_quality"]=json!({"mode":"saved_style","style_id":"11111111111111111111111111111111",
            "style_sha256":"2222222222222222222222222222222222222222222222222222222222222222",
            "controls":{"sensitive_fixture":"never_project_this"}});
        let p=project(&workspace(vec![r.clone()])).unwrap();let rendered=serde_json::to_string(&p.runs).unwrap();
        assert!(rendered.contains("saved_style"));assert!(!rendered.contains("style_sha256")&&!rendered.contains("never_project_this")&&!rendered.contains("style_id"));
        r["unknown_provider_token"]=json!("fixture");assert!(project(&workspace(vec![r])).is_none());
        let mut v=workspace(vec![]);v["runFreshness"]["observedAt"]=json!(null);assert!(project(&v).is_none());
    }
}
