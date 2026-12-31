//! Test-only inert native read-operation metadata. Never register as IPC.
//! No transport, URLs, caller headers, credentials, writes or auth. The
//! existing server is authoritative. Even reviewed read descriptors are
//! unsupported for runtime until separate native transport/session review.
#![cfg(test)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InvalidMetadata {
    UnknownOperation,
    InvalidField,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReadName {
    Readiness, Workspace, ProfileRead, AvatarRead, CreatorAvatar,
    ResourceMonitor, ApiMonitor, UptimeMonitor, PipelineList, PipelineDetail,
    PipelineView, PipelineReport, LifecycleList, AssignmentRead, UserList,
    VisualQualityRead, UploadCandidates,
}
impl ReadName {
    fn parse(value: &str) -> Result<Self, InvalidMetadata> {
        Ok(match value {
            "readiness" => Self::Readiness,
            "workspace" => Self::Workspace,
            "profileRead" => Self::ProfileRead,
            "avatarRead" => Self::AvatarRead,
            "creatorAvatar" => Self::CreatorAvatar,
            "resourceMonitor" => Self::ResourceMonitor,
            "apiMonitor" => Self::ApiMonitor,
            "uptimeMonitor" => Self::UptimeMonitor,
            "pipelineList" => Self::PipelineList,
            "pipelineDetail" => Self::PipelineDetail,
            "pipelineView" => Self::PipelineView,
            "pipelineReport" => Self::PipelineReport,
            "lifecycleList" => Self::LifecycleList,
            "assignmentRead" => Self::AssignmentRead,
            "userList" => Self::UserList,
            "visualQualityRead" => Self::VisualQualityRead,
            "uploadCandidates" => Self::UploadCandidates,
            _ => return Err(InvalidMetadata::UnknownOperation),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pipeline {
    Audio, Builder, DataAnalysis, Design, Documents, ECommerce, Education,
    GameDevelopment, Marketing, Orchestration, Projects, Research, Security,
    Software, Support,
}
impl Pipeline {
    fn parse(value: &str) -> Result<Self, InvalidMetadata> {
        Ok(match value {
            "audio" => Self::Audio,
            "builder" => Self::Builder,
            "data-analysis" => Self::DataAnalysis,
            "design" => Self::Design,
            "documents" => Self::Documents,
            "e-commerce" => Self::ECommerce,
            "education" => Self::Education,
            "game-development" => Self::GameDevelopment,
            "marketing" => Self::Marketing,
            "orchestration" => Self::Orchestration,
            "projects" => Self::Projects,
            "research" => Self::Research,
            "security" => Self::Security,
            "software" => Self::Software,
            "support" => Self::Support,
            _ => return Err(InvalidMetadata::InvalidField),
        })
    }
    fn as_str(self) -> &'static str {
        match self {
            Self::Audio=>"audio", Self::Builder=>"builder",
            Self::DataAnalysis=>"data-analysis", Self::Design=>"design",
            Self::Documents=>"documents", Self::ECommerce=>"e-commerce",
            Self::Education=>"education", Self::GameDevelopment=>"game-development",
            Self::Marketing=>"marketing", Self::Orchestration=>"orchestration",
            Self::Projects=>"projects", Self::Research=>"research",
            Self::Security=>"security", Self::Software=>"software", Self::Support=>"support",
        }
    }
}

fn reserved(value: &str) -> bool {
    matches!(value, "constructor" | "prototype" | "__proto__")
}
fn generic_id(value: &str) -> bool {
    let bytes = value.as_bytes();
    !bytes.is_empty() && bytes.len() <= 64 && !reserved(value)
        && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes.iter().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
}
fn native_id(value: &str) -> bool {
    let bytes = value.as_bytes();
    !bytes.is_empty() && bytes.len() <= 100 && !reserved(value)
        && bytes[0].is_ascii_alphanumeric()
        && bytes.iter().all(|b| b.is_ascii_alphanumeric() || matches!(*b, b'-'|b'_'))
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct GenericRun(String);
impl GenericRun {
    fn new(value: &str) -> Result<Self, InvalidMetadata> {
        if generic_id(value) && !value.starts_with("draft-") {
            Ok(Self(value.into()))
        } else { Err(InvalidMetadata::InvalidField) }
    }
    fn as_str(&self) -> &str { &self.0 }
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct VideoRun(String);
impl VideoRun {
    fn new(value: &str) -> Result<Self, InvalidMetadata> {
        if native_id(value) && !value.starts_with("draft-") {
            Ok(Self(value.into()))
        } else { Err(InvalidMetadata::InvalidField) }
    }
    fn as_str(&self) -> &str { &self.0 }
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct AssignmentRun(String);
impl AssignmentRun {
    fn new(value: &str) -> Result<Self, InvalidMetadata> {
        if !value.is_empty() && value.len() <= 100 && !reserved(value) && !value.starts_with("draft-")
            && value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-'|b'_')) {
            Ok(Self(value.into()))
        } else { Err(InvalidMetadata::InvalidField) }
    }
    fn as_str(&self) -> &str { &self.0 }
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct ReportStep(String);
impl ReportStep {
    fn new(value: &str) -> Result<Self, InvalidMetadata> {
        if generic_id(value) { Ok(Self(value.into())) }
        else { Err(InvalidMetadata::InvalidField) }
    }
    fn as_str(&self) -> &str { &self.0 }
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct CreationInstance(String);
impl CreationInstance {
    fn new(value: &str) -> Result<Self, InvalidMetadata> {
        if value.len() == 32 && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
            Ok(Self(value.into()))
        } else { Err(InvalidMetadata::InvalidField) }
    }
    fn as_str(&self) -> &str { &self.0 }
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct OwnerCursor(String);
impl OwnerCursor {
    fn new(value: &str) -> Result<Self, InvalidMetadata> {
        if value.len() == 22 && value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b,b'-'|b'_')) {
            Ok(Self(value.into()))
        } else { Err(InvalidMetadata::InvalidField) }
    }
    fn as_str(&self) -> &str { &self.0 }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SafeVersion(u64);
impl SafeVersion {
    fn new(value: u64) -> Result<Self, InvalidMetadata> {
        if (1..=9_007_199_254_740_991).contains(&value) {
            Ok(Self(value))
        } else { Err(InvalidMetadata::InvalidField) }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UserStatus { All, Pending }
impl UserStatus {
    fn parse(value: &str) -> Result<Self, InvalidMetadata> {
        match value {
            "all"=>Ok(Self::All), "pending"=>Ok(Self::Pending),
            _=>Err(InvalidMetadata::InvalidField),
        }
    }
    fn as_str(self) -> &'static str {
        match self { Self::All=>"all", Self::Pending=>"pending" }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PipelineView { Handoffs, Recovery, Quality, Review, Analytics }
impl PipelineView {
    fn parse(value: &str) -> Result<Self, InvalidMetadata> {
        Ok(match value {
            "handoffs"=>Self::Handoffs, "recovery"=>Self::Recovery,
            "quality"=>Self::Quality, "review"=>Self::Review,
            "analytics"=>Self::Analytics, _=>return Err(InvalidMetadata::InvalidField),
        })
    }
    fn as_str(self) -> &'static str {
        match self {
            Self::Handoffs=>"handoffs", Self::Recovery=>"recovery",
            Self::Quality=>"quality", Self::Review=>"review", Self::Analytics=>"analytics",
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
enum CreatorRun {
    Generic { pipeline: Pipeline, run: GenericRun },
    Video(VideoRun),
}
impl CreatorRun {
    fn parts(&self) -> (&str,&str) {
        match self {
            Self::Generic {pipeline,run} => (pipeline.as_str(),run.as_str()),
            Self::Video(run) => ("video",run.as_str()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ReadOperation {
    Readiness,
    Workspace,
    ProfileRead,
    AvatarRead { version: Option<SafeVersion> },
    CreatorAvatar { scope: CreatorRun, instance: CreationInstance, version: SafeVersion },
    ResourceMonitor,
    ApiMonitor,
    UptimeMonitor,
    PipelineList,
    PipelineDetail { pipeline: Pipeline, run: GenericRun },
    PipelineView { pipeline: Pipeline, run: GenericRun, view: PipelineView },
    PipelineReport { pipeline: Pipeline, run: GenericRun, step: ReportStep },
    LifecycleList,
    AssignmentRead { run: AssignmentRun },
    UserList { status: Option<UserStatus>, after: Option<OwnerCursor> },
    VisualQualityRead,
    UploadCandidates,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    PublicReadiness,
    CurrentAccountProjection,
    CurrentOwnAccount,
    ApprovedCreatorProjection,
    EffectiveFull,
    ApprovedReadOnlyOrFull,
    VerifiedCompletedReport,
    CreatorEligibilityProjection,
    ExactAssignmentScope,
    VerifiedWorkflowOwner,
    VerifiedCreatorSource,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Availability { UnsupportedAwaitingIntegration }

/// Descriptive metadata for unit-fixture equality only. This struct contains
/// no origin, auth, body or headers and cannot invoke an actual request.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ReadDescriptor {
    name: ReadName,
    method: &'static str,
    path: String,
    scope: Scope,
    availability: Availability,
}
impl ReadDescriptor {
    const fn runtime_enabled(&self) -> bool { false }
}
impl ReadOperation {
    fn descriptor(&self) -> ReadDescriptor {
        use ReadName as N;
        use Scope as S;
        let (name,path,scope) = match self {
            Self::Readiness => (N::Readiness,"/api/readiness".into(),S::PublicReadiness),
            Self::Workspace => (N::Workspace,"/api/workspace".into(),S::CurrentAccountProjection),
            Self::ProfileRead => (N::ProfileRead,"/api/profile".into(),S::CurrentOwnAccount),
            Self::AvatarRead {version} => (N::AvatarRead, match version {
                Some(v)=>format!("/api/profile/avatar?v={}",v.0),
                None=>"/api/profile/avatar".into(),
            },S::CurrentOwnAccount),
            Self::CreatorAvatar {scope,instance,version} => {
                let (pipeline,run)=scope.parts();
                (N::CreatorAvatar,format!("/api/run-creator/{}/{}/{}/avatar?v={}",pipeline,run,instance.as_str(),version.0),S::ApprovedCreatorProjection)
            },
            Self::ResourceMonitor => (N::ResourceMonitor,"/api/resources".into(),S::EffectiveFull),
            Self::ApiMonitor => (N::ApiMonitor,"/api/api-monitor".into(),S::EffectiveFull),
            Self::UptimeMonitor => (N::UptimeMonitor,"/api/uptime-monitor".into(),S::EffectiveFull),
            Self::PipelineList => (N::PipelineList,"/api/pipelines".into(),S::ApprovedReadOnlyOrFull),
            Self::PipelineDetail {pipeline,run} => (N::PipelineDetail,format!("/api/pipelines/{}/{}",pipeline.as_str(),run.as_str()),S::ApprovedReadOnlyOrFull),
            Self::PipelineView {pipeline,run,view} => (N::PipelineView,format!("/api/pipelines/{}/{}/{}",pipeline.as_str(),run.as_str(),view.as_str()),S::ApprovedReadOnlyOrFull),
            Self::PipelineReport {pipeline,run,step} => (N::PipelineReport,format!("/api/pipelines/{}/{}/reports/{}",pipeline.as_str(),run.as_str(),step.as_str()),S::VerifiedCompletedReport),
            Self::LifecycleList => (N::LifecycleList,"/api/run-lifecycle".into(),S::CreatorEligibilityProjection),
            Self::AssignmentRead {run} => (N::AssignmentRead,format!("/api/assignment-plan?run={}",run.as_str()),S::ExactAssignmentScope),
            Self::UserList {status,after} => {
                let path=match (status,after) {
                    (Some(s),Some(c))=>format!("/api/users?status={}&after={}",s.as_str(),c.as_str()),
                    (Some(s),None)=>format!("/api/users?status={}",s.as_str()),
                    (None,Some(c))=>format!("/api/users?after={}",c.as_str()),
                    (None,None)=>"/api/users".into(),
                };
                (N::UserList,path,S::VerifiedWorkflowOwner)
            },
            Self::VisualQualityRead => (N::VisualQualityRead,"/api/visual-quality".into(),S::EffectiveFull),
            Self::UploadCandidates => (N::UploadCandidates,"/api/upload".into(),S::VerifiedCreatorSource),
        };
        ReadDescriptor {name,method:"GET",path,scope,availability:Availability::UnsupportedAwaitingIntegration}
    }
}

#[test]
fn fixed_read_names_only_and_all_unsupported() {
    let cases=[
        (ReadOperation::Readiness,"readiness","/api/readiness"),
        (ReadOperation::Workspace,"workspace","/api/workspace"),
        (ReadOperation::ProfileRead,"profileRead","/api/profile"),
        (ReadOperation::AvatarRead{version:None},"avatarRead","/api/profile/avatar"),
        (ReadOperation::CreatorAvatar{scope:CreatorRun::Video(VideoRun::new("My_Run").unwrap()),instance:CreationInstance::new(&"a".repeat(32)).unwrap(),version:SafeVersion::new(1).unwrap()},"creatorAvatar","/api/run-creator/video/My_Run/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/avatar?v=1"),
        (ReadOperation::ResourceMonitor,"resourceMonitor","/api/resources"),
        (ReadOperation::ApiMonitor,"apiMonitor","/api/api-monitor"),
        (ReadOperation::UptimeMonitor,"uptimeMonitor","/api/uptime-monitor"),
        (ReadOperation::PipelineList,"pipelineList","/api/pipelines"),
        (ReadOperation::PipelineDetail{pipeline:Pipeline::Software,run:GenericRun::new("run-1").unwrap()},"pipelineDetail","/api/pipelines/software/run-1"),
        (ReadOperation::PipelineView{pipeline:Pipeline::Software,run:GenericRun::new("run-1").unwrap(),view:PipelineView::Analytics},"pipelineView","/api/pipelines/software/run-1/analytics"),
        (ReadOperation::PipelineReport{pipeline:Pipeline::Software,run:GenericRun::new("run-1").unwrap(),step:ReportStep::new("01-stage").unwrap()},"pipelineReport","/api/pipelines/software/run-1/reports/01-stage"),
        (ReadOperation::LifecycleList,"lifecycleList","/api/run-lifecycle"),
        (ReadOperation::AssignmentRead{run:AssignmentRun::new("Run_1").unwrap()},"assignmentRead","/api/assignment-plan?run=Run_1"),
        (ReadOperation::UserList{status:None,after:None},"userList","/api/users"),
        (ReadOperation::VisualQualityRead,"visualQualityRead","/api/visual-quality"),
        (ReadOperation::UploadCandidates,"uploadCandidates","/api/upload"),
    ];
    for (operation,name,path) in cases {
        let descriptor=operation.descriptor();
        assert_eq!(descriptor.name,ReadName::parse(name).unwrap());
        assert_eq!(descriptor.method,"GET");
        assert_eq!(descriptor.path,path);
        assert_eq!(descriptor.availability,Availability::UnsupportedAwaitingIntegration);
        assert!(!descriptor.runtime_enabled());
    }
    for bad in ["fetch","request","workspace?x=1","/api/workspace","GET","POST","emailStart","emailVerify","logout","profileName","lifecycleDelete","pipelineComplete","socialCallback","runHandoffPut","healthz","http://example.invalid","Workspace"] {
        assert!(ReadName::parse(bad).is_err(),"{bad}");
    }
}
#[test]
fn catalog_scope_and_fixed_views() {
    for id in ["audio","builder","data-analysis","design","documents","e-commerce","education","game-development","marketing","orchestration","projects","research","security","software","support"] {
        assert_eq!(Pipeline::parse(id).unwrap().as_str(),id);
    }
    for bad in ["video","unknown","constructor","../software","software%2Fother","software?x=1","Software"]{assert!(Pipeline::parse(bad).is_err());}
    for view in ["handoffs","recovery","quality","review","analytics"] { assert_eq!(PipelineView::parse(view).unwrap().as_str(),view); }
    for bad in ["agents","reports","all","../review","analytics?x=1"] {assert!(PipelineView::parse(bad).is_err());}
}
#[test]
fn typed_segments_reject_injection_reserved_and_legacy_drafts() {
    for bad in ["","draft-run","../run","run%2f","run/other","run?x","constructor","prototype","__proto__","UPPER","a b","é"] {
        assert!(GenericRun::new(bad).is_err(),"{bad}");
    }
    assert!(GenericRun::new(&"a".repeat(65)).is_err());
    assert!(GenericRun::new(&"a".repeat(64)).is_ok());
    for bad in ["","draft-run","../run","run%2f","run/foo","run?x","constructor","__proto__","é"] {
        assert!(VideoRun::new(bad).is_err());assert!(AssignmentRun::new(bad).is_err());
    }
    assert!(VideoRun::new(&"a".repeat(101)).is_err());
    assert!(AssignmentRun::new("run&admin=true").is_err());
    assert!(ReportStep::new("/reports").is_err());
    assert!(CreationInstance::new(&"G".repeat(32)).is_err());
    assert!(CreationInstance::new(&"a".repeat(31)).is_err());
}
#[test]
fn avatar_and_owner_cursor_bounds() {
    let avatar=ReadOperation::AvatarRead{version:Some(SafeVersion::new(123).unwrap())}.descriptor();
    assert_eq!(avatar.path,"/api/profile/avatar?v=123");
    assert!(SafeVersion::new(0).is_err());
    assert!(SafeVersion::new(9_007_199_254_740_992).is_err());
    assert!(SafeVersion::new(9_007_199_254_740_991).is_ok());
    assert!(OwnerCursor::new(&"x".repeat(21)).is_err());
    assert!(OwnerCursor::new("aaaaaaaaaaaaa?aaaaaaa").is_err());
    let only_cursor=ReadOperation::UserList{status:None,after:Some(OwnerCursor::new(&"a".repeat(22)).unwrap())}.descriptor();
    assert_eq!(only_cursor.path,format!("/api/users?after={}","a".repeat(22)));
    let both=ReadOperation::UserList{status:Some(UserStatus::parse("pending").unwrap()),after:Some(OwnerCursor::new(&"a".repeat(22)).unwrap())}.descriptor();
    assert_eq!(both.path,format!("/api/users?status=pending&after={}","a".repeat(22)));
    assert!(UserStatus::parse("all&after=other").is_err());
    assert_eq!(both.scope,Scope::VerifiedWorkflowOwner);
    assert_eq!(ReadOperation::ApiMonitor.descriptor().scope,Scope::EffectiveFull);
}
#[test]
fn creator_generic_and_video_types_preserve_backend_scope_shapes() {
    let desc=ReadOperation::CreatorAvatar {
        scope:CreatorRun::Generic{pipeline:Pipeline::Builder,run:GenericRun::new("run-1").unwrap()},
        instance:CreationInstance::new(&"b".repeat(32)).unwrap(),version:SafeVersion::new(9).unwrap(),
    }.descriptor();
    assert_eq!(desc.path,format!("/api/run-creator/builder/run-1/{}/avatar?v=9","b".repeat(32)));
    assert_eq!(desc.scope,Scope::ApprovedCreatorProjection);
    assert!(GenericRun::new("My_Video").is_err());
    assert!(VideoRun::new("My_Video").is_ok());
}
