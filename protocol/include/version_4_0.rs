// Generated from the 4.0 client Lua descriptor tables.
// New messages supplement the existing protocol without dropping legacy fields.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act244ActiveTalentReply {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
    #[prost(message, optional, tag = "2")]
    pub talent: ::core::option::Option<Act244TalentNo>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act244ActiveTalentRequest {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub talent_id: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act244ChallengeEpisodeNo {
    #[prost(int32, optional, tag = "1")]
    pub episode_id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub max_score: ::core::option::Option<i32>,
    #[prost(int64, optional, tag = "3")]
    pub next_round_time: ::core::option::Option<i64>,
    #[prost(bool, optional, tag = "4")]
    pub is_unlock: ::core::option::Option<bool>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act244ChallengeNo {
    #[prost(message, repeated, tag = "1")]
    pub challenge_episodes: ::prost::alloc::vec::Vec<Act244ChallengeEpisodeNo>,
    #[prost(int32, repeated, packed = "false", tag = "2")]
    pub curr_episode_ids: ::prost::alloc::vec::Vec<i32>,
    #[prost(int64, optional, tag = "3")]
    pub total_score: ::core::option::Option<i64>,
    #[prost(int32, optional, tag = "4")]
    pub received_bonus_id: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act244EpisodeNo {
    #[prost(int32, optional, tag = "1")]
    pub episode_id: ::core::option::Option<i32>,
    #[prost(int32, repeated, packed = "false", tag = "2")]
    pub stars: ::prost::alloc::vec::Vec<i32>,
    #[prost(bool, optional, tag = "3")]
    pub is_pass: ::core::option::Option<bool>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act244EpisodePush {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
    #[prost(message, repeated, tag = "2")]
    pub update_episodes: ::prost::alloc::vec::Vec<Act244EpisodeNo>,
    #[prost(message, optional, tag = "3")]
    pub update_challenge: ::core::option::Option<Act244ChallengeNo>,
    #[prost(message, repeated, tag = "4")]
    pub update_heros: ::prost::alloc::vec::Vec<Act244HeroNo>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act244HeroNo {
    #[prost(int32, optional, tag = "1")]
    pub hero_id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub level: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act244ItemNo {
    #[prost(int32, optional, tag = "1")]
    pub item_id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub num: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act244ItemPush {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
    #[prost(message, repeated, tag = "2")]
    pub update_items: ::prost::alloc::vec::Vec<Act244ItemNo>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act244ModifyTeamIndexReply {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub team_index: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act244ModifyTeamIndexRequest {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub team_index: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act244ModifyTeamReply {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub team_index: ::core::option::Option<i32>,
    #[prost(message, optional, tag = "3")]
    pub team: ::core::option::Option<Act244TeamNo>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act244ModifyTeamRequest {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub team_index: ::core::option::Option<i32>,
    #[prost(int32, repeated, packed = "false", tag = "3")]
    pub hero_ids: ::prost::alloc::vec::Vec<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act244ReceiveChallengeBonusReply {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub received_bonus_id: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act244ReceiveChallengeBonusRequest {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act244ReceiveStarBonusReply {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub received_bonus_id: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act244ReceiveStarBonusRequest {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act244ResetTalentReply {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub talent_branch: ::core::option::Option<i32>,
    #[prost(message, repeated, tag = "3")]
    pub talents: ::prost::alloc::vec::Vec<Act244TalentNo>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act244ResetTalentRequest {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub talent_branch: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act244SettleEpisodeReply {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub episode_id: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act244SettleEpisodeRequest {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub episode_id: ::core::option::Option<i32>,
    #[prost(bool, optional, tag = "3")]
    pub is_pass: ::core::option::Option<bool>,
    #[prost(int32, repeated, packed = "false", tag = "4")]
    pub stars: ::prost::alloc::vec::Vec<i32>,
    #[prost(int32, optional, tag = "5")]
    pub score: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act244StartEpisodeReply {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub episode_id: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act244StartEpisodeRequest {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub episode_id: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act244TalentNo {
    #[prost(int32, optional, tag = "1")]
    pub talent_id: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act244TeamNo {
    #[prost(int32, optional, tag = "1")]
    pub index: ::core::option::Option<i32>,
    #[prost(int32, repeated, packed = "false", tag = "2")]
    pub hero_id: ::prost::alloc::vec::Vec<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act244UpgradeHeroReply {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
    #[prost(message, optional, tag = "2")]
    pub hero: ::core::option::Option<Act244HeroNo>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act244UpgradeHeroRequest {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub hero_id: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act245GetInfoReply {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
    #[prost(message, repeated, tag = "2")]
    pub summoned_infos: ::prost::alloc::vec::Vec<Act245SummonedInfo>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act245GetInfoRequest {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act245SummonReply {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
    #[prost(int32, repeated, packed = "false", tag = "2")]
    pub reward_ids: ::prost::alloc::vec::Vec<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act245SummonRequest {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub count: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act245SummonedInfo {
    #[prost(int32, optional, tag = "1")]
    pub reward_id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub summoned_count: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act246CardInfo {
    #[prost(int32, optional, tag = "1")]
    pub card_id: ::core::option::Option<i32>,
    #[prost(bool, optional, tag = "2")]
    pub unlocked: ::core::option::Option<bool>,
    #[prost(message, repeated, tag = "3")]
    pub opened_blocks: ::prost::alloc::vec::Vec<Act246OpenedBlock>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act246OpenedBlock {
    #[prost(int32, optional, tag = "1")]
    pub reward_id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub top_left_index: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "3")]
    pub bottom_right_index: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act246ScratchReply {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub card_id: ::core::option::Option<i32>,
    #[prost(message, optional, tag = "3")]
    pub card: ::core::option::Option<Act246CardInfo>,
    #[prost(int32, optional, tag = "4")]
    pub reward_id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "5")]
    pub unlocked_card_id: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct Act246ScratchRequest {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub card_id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "3")]
    pub index: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct AssistDungeonRecord {
    #[prost(int64, optional, tag = "1")]
    pub user_id: ::core::option::Option<i64>,
    #[prost(string, optional, tag = "2")]
    pub username: ::core::option::Option<::prost::alloc::string::String>,
    #[prost(int32, optional, tag = "3")]
    pub portrait: ::core::option::Option<i32>,
    #[prost(int64, optional, tag = "4")]
    pub hero_uid: ::core::option::Option<i64>,
    #[prost(int32, optional, tag = "5")]
    pub count: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct AssistDungeonStat {
    #[prost(int32, optional, tag = "1")]
    #[serde(rename = "type")]
    pub r#type: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub count: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "3")]
    pub max_result: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct AssistHeroStat {
    #[prost(int64, optional, tag = "1")]
    pub hero_uid: ::core::option::Option<i64>,
    #[prost(int32, optional, tag = "2")]
    pub count: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct AssistRecordGetDungeonRecordReply {
    #[prost(message, repeated, tag = "1")]
    pub records: ::prost::alloc::vec::Vec<AssistDungeonRecord>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct AssistRecordGetDungeonRecordRequest {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct AssistRecordGetInfoReply {
    #[prost(message, optional, tag = "1")]
    pub record_info: ::core::option::Option<AssistRecordInfo>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct AssistRecordGetInfoRequest {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct AssistRecordInfo {
    #[prost(message, repeated, tag = "1")]
    pub hero_stats: ::prost::alloc::vec::Vec<AssistHeroStat>,
    #[prost(message, repeated, tag = "2")]
    pub dungeon_stats: ::prost::alloc::vec::Vec<AssistDungeonStat>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeAreaExplorationProp {
    #[prost(int32, optional, tag = "1")]
    pub progress: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub remain_round: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeAttributeContainer {
    #[prost(message, repeated, tag = "1")]
    pub attributes: ::prost::alloc::vec::Vec<CollegeAttributeValue>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeAttributeValue {
    #[prost(int32, optional, tag = "1")]
    pub id: ::core::option::Option<i32>,
    #[prost(string, optional, tag = "2")]
    pub value: ::core::option::Option<::prost::alloc::string::String>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeBag {
    #[prost(message, repeated, tag = "1")]
    pub items: ::prost::alloc::vec::Vec<CollegeBagItem>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeBagItem {
    #[prost(int32, optional, tag = "1")]
    pub uid: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "3")]
    pub count: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeBuilding {
    #[prost(int32, optional, tag = "1")]
    pub id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub level: ::core::option::Option<i32>,
    #[prost(int32, repeated, packed = "false", tag = "3")]
    pub slot_character_uid: ::prost::alloc::vec::Vec<i32>,
    #[prost(message, optional, tag = "4")]
    pub refined_prop: ::core::option::Option<CollegeBuildingRefinedProp>,
    #[prost(message, optional, tag = "5")]
    pub recruitment_prop: ::core::option::Option<CollegeBuildingRecruitmentProp>,
    #[prost(message, optional, tag = "6")]
    pub attribute_container: ::core::option::Option<CollegeAttributeContainer>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeBuildingBox {
    #[prost(message, repeated, tag = "1")]
    pub buildings: ::prost::alloc::vec::Vec<CollegeBuilding>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeBuildingConfirmEntryReply {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeBuildingConfirmEntryRequest {
    #[prost(int32, optional, tag = "1")]
    #[serde(rename = "type")]
    pub r#type: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeBuildingLockEntryReply {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeBuildingLockEntryRequest {
    #[prost(int32, optional, tag = "1")]
    pub uid: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub entry_index: ::core::option::Option<i32>,
    #[prost(bool, optional, tag = "3")]
    pub lock: ::core::option::Option<bool>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeBuildingRecruitmentConfirmReply {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeBuildingRecruitmentConfirmRequest {
    #[prost(int32, optional, tag = "1")]
    #[serde(rename = "type")]
    pub r#type: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub index: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeBuildingRecruitmentProp {
    #[prost(message, repeated, tag = "1")]
    pub characters: ::prost::alloc::vec::Vec<CollegeCharacter>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeBuildingRecruitmentReply {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeBuildingRecruitmentRequest {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeBuildingRefinedProp {
    #[prost(int32, optional, tag = "1")]
    pub uid: ::core::option::Option<i32>,
    #[prost(int32, repeated, packed = "false", tag = "2")]
    pub new_entry_id: ::prost::alloc::vec::Vec<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeBuildingRefinedReply {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeBuildingRefinedRequest {
    #[prost(int32, optional, tag = "1")]
    pub uid: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeBuildingSlotOperReply {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeBuildingSlotOperRequest {
    #[prost(int32, optional, tag = "1")]
    pub id: ::core::option::Option<i32>,
    #[prost(int32, repeated, packed = "false", tag = "2")]
    pub uid: ::prost::alloc::vec::Vec<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeBuildingUpgradeReply {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeBuildingUpgradeRequest {
    #[prost(int32, optional, tag = "1")]
    pub id: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeCharacter {
    #[prost(int32, optional, tag = "1")]
    pub uid: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub id: ::core::option::Option<i32>,
    #[prost(message, repeated, tag = "3")]
    pub entries: ::prost::alloc::vec::Vec<CollegeEntry>,
    #[prost(int32, optional, tag = "4")]
    pub level: ::core::option::Option<i32>,
    #[prost(message, optional, tag = "5")]
    pub attribute_container: ::core::option::Option<CollegeAttributeContainer>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeCharacterBox {
    #[prost(message, repeated, tag = "1")]
    pub characters: ::prost::alloc::vec::Vec<CollegeCharacter>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeCharacterDismissReply {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeCharacterDismissRequest {
    #[prost(int32, optional, tag = "1")]
    pub uid: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeCharacterUpgradeReply {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeCharacterUpgradeRequest {
    #[prost(int32, optional, tag = "1")]
    pub uid: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeClientDataUpdateReply {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeClientDataUpdateRequest {
    #[prost(string, optional, tag = "1")]
    pub client_data: ::core::option::Option<::prost::alloc::string::String>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeEndRoundReply {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeEndRoundRequest {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeEntry {
    #[prost(int32, optional, tag = "1")]
    pub id: ::core::option::Option<i32>,
    #[prost(bool, optional, tag = "2")]
    pub locked: ::core::option::Option<bool>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeEventBox {
    #[prost(int32, repeated, packed = "false", tag = "1")]
    pub event_id: ::prost::alloc::vec::Vec<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeEventOptionReply {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeEventOptionRequest {
    #[prost(int32, optional, tag = "1")]
    pub event_id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub option_index: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeHotfix1Reply {
    #[prost(int32, repeated, packed = "false", tag = "1")]
    pub int_params: ::prost::alloc::vec::Vec<i32>,
    #[prost(string, repeated, tag = "2")]
    pub str_params: ::prost::alloc::vec::Vec<::prost::alloc::string::String>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeHotfix1Request {
    #[prost(int32, repeated, packed = "false", tag = "1")]
    pub int_params: ::prost::alloc::vec::Vec<i32>,
    #[prost(string, repeated, tag = "2")]
    pub str_params: ::prost::alloc::vec::Vec<::prost::alloc::string::String>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeHotfix2Reply {
    #[prost(int32, repeated, packed = "false", tag = "1")]
    pub int_params: ::prost::alloc::vec::Vec<i32>,
    #[prost(string, repeated, tag = "2")]
    pub str_params: ::prost::alloc::vec::Vec<::prost::alloc::string::String>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeHotfix2Request {
    #[prost(int32, repeated, packed = "false", tag = "1")]
    pub int_params: ::prost::alloc::vec::Vec<i32>,
    #[prost(string, repeated, tag = "2")]
    pub str_params: ::prost::alloc::vec::Vec<::prost::alloc::string::String>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeHotfix3Reply {
    #[prost(int32, repeated, packed = "false", tag = "1")]
    pub int_params: ::prost::alloc::vec::Vec<i32>,
    #[prost(string, repeated, tag = "2")]
    pub str_params: ::prost::alloc::vec::Vec<::prost::alloc::string::String>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeHotfix3Request {
    #[prost(int32, repeated, packed = "false", tag = "1")]
    pub int_params: ::prost::alloc::vec::Vec<i32>,
    #[prost(string, repeated, tag = "2")]
    pub str_params: ::prost::alloc::vec::Vec<::prost::alloc::string::String>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeMilestoneActiveNodeReply {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeMilestoneActiveNodeRequest {
    #[prost(int32, optional, tag = "1")]
    pub id: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeMilestoneBox {
    #[prost(int32, optional, tag = "1")]
    pub score: ::core::option::Option<i32>,
    #[prost(int32, repeated, packed = "false", tag = "2")]
    pub gain_id: ::prost::alloc::vec::Vec<i32>,
    #[prost(message, repeated, tag = "3")]
    pub theme: ::prost::alloc::vec::Vec<CollegeMilestoneTheme>,
    #[prost(int32, repeated, packed = "false", tag = "4")]
    pub read_state_id: ::prost::alloc::vec::Vec<i32>,
    #[prost(int32, repeated, packed = "false", tag = "5")]
    pub last_chain_id: ::prost::alloc::vec::Vec<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeMilestoneClaimReply {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeMilestoneClaimRequest {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeMilestoneReadStateReply {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeMilestoneReadStateRequest {
    #[prost(int32, optional, tag = "1")]
    pub id: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeMilestoneTheme {
    #[prost(int32, optional, tag = "1")]
    pub id: ::core::option::Option<i32>,
    #[prost(int32, repeated, packed = "false", tag = "2")]
    pub unlock_id: ::prost::alloc::vec::Vec<i32>,
    #[prost(int32, repeated, packed = "false", tag = "3")]
    pub active_id: ::prost::alloc::vec::Vec<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegePlayer {
    #[prost(message, optional, tag = "1")]
    pub status_box: ::core::option::Option<CollegeStatusBox>,
    #[prost(message, optional, tag = "2")]
    pub attribute_container: ::core::option::Option<CollegeAttributeContainer>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegePush {
    #[prost(int32, optional, tag = "1")]
    #[serde(rename = "type")]
    pub r#type: ::core::option::Option<i32>,
    #[prost(int32, repeated, packed = "false", tag = "2")]
    pub int_params: ::prost::alloc::vec::Vec<i32>,
    #[prost(string, repeated, tag = "3")]
    pub str_params: ::prost::alloc::vec::Vec<::prost::alloc::string::String>,
    #[prost(message, repeated, tag = "4")]
    pub building: ::prost::alloc::vec::Vec<CollegeBuilding>,
    #[prost(message, repeated, tag = "5")]
    pub area: ::prost::alloc::vec::Vec<CollegeWorldMapArea>,
    #[prost(message, repeated, tag = "6")]
    pub task: ::prost::alloc::vec::Vec<CollegeTask>,
    #[prost(message, repeated, tag = "7")]
    pub character: ::prost::alloc::vec::Vec<CollegeCharacter>,
    #[prost(message, repeated, tag = "8")]
    pub item: ::prost::alloc::vec::Vec<CollegeBagItem>,
    #[prost(message, optional, tag = "9")]
    pub prop: ::core::option::Option<CollegeSceneProp>,
    #[prost(message, repeated, tag = "10")]
    pub status: ::prost::alloc::vec::Vec<CollegeStatus>,
    #[prost(message, optional, tag = "11")]
    pub event_box: ::core::option::Option<CollegeEventBox>,
    #[prost(message, optional, tag = "12")]
    pub player: ::core::option::Option<CollegePlayer>,
    #[prost(message, repeated, tag = "13")]
    pub theme: ::prost::alloc::vec::Vec<CollegeMilestoneTheme>,
    #[prost(message, optional, tag = "14")]
    pub scene: ::core::option::Option<CollegeScene>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegePushs {
    #[prost(message, repeated, tag = "1")]
    pub pushs: ::prost::alloc::vec::Vec<CollegePush>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeScene {
    #[prost(message, optional, tag = "1")]
    pub prop: ::core::option::Option<CollegeSceneProp>,
    #[prost(message, optional, tag = "2")]
    pub building_box: ::core::option::Option<CollegeBuildingBox>,
    #[prost(message, optional, tag = "3")]
    pub task_box: ::core::option::Option<CollegeTaskBox>,
    #[prost(message, optional, tag = "4")]
    pub bag: ::core::option::Option<CollegeBag>,
    #[prost(message, optional, tag = "5")]
    pub world_map: ::core::option::Option<CollegeWorldMap>,
    #[prost(message, optional, tag = "6")]
    pub milestone_box: ::core::option::Option<CollegeMilestoneBox>,
    #[prost(message, optional, tag = "7")]
    pub character_box: ::core::option::Option<CollegeCharacterBox>,
    #[prost(message, optional, tag = "8")]
    pub event_box: ::core::option::Option<CollegeEventBox>,
    #[prost(message, optional, tag = "9")]
    pub player: ::core::option::Option<CollegePlayer>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeSceneInfoReply {
    #[prost(message, optional, tag = "1")]
    pub scene: ::core::option::Option<CollegeScene>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeSceneInfoRequest {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeSceneProp {
    #[prost(string, repeated, tag = "1")]
    pub hotfix: ::prost::alloc::vec::Vec<::prost::alloc::string::String>,
    #[prost(string, optional, tag = "2")]
    pub client_data: ::core::option::Option<::prost::alloc::string::String>,
    #[prost(int32, optional, tag = "3")]
    pub stage: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "4")]
    pub round: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeStatus {
    #[prost(int32, optional, tag = "1")]
    pub uid: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "3")]
    pub end_round: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeStatusBox {
    #[prost(message, repeated, tag = "1")]
    pub statuses: ::prost::alloc::vec::Vec<CollegeStatus>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeTask {
    #[prost(int32, optional, tag = "1")]
    pub id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub progress: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "3")]
    pub state: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeTaskBox {
    #[prost(message, repeated, tag = "1")]
    pub tasks: ::prost::alloc::vec::Vec<CollegeTask>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeWorldMap {
    #[prost(message, repeated, tag = "1")]
    pub areas: ::prost::alloc::vec::Vec<CollegeWorldMapArea>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeWorldMapArea {
    #[prost(int32, optional, tag = "1")]
    pub id: ::core::option::Option<i32>,
    #[prost(int32, repeated, packed = "false", tag = "2")]
    pub slot_character_uid: ::prost::alloc::vec::Vec<i32>,
    #[prost(message, optional, tag = "3")]
    pub exploration_prop: ::core::option::Option<CollegeAreaExplorationProp>,
    #[prost(message, optional, tag = "4")]
    pub attribute_container: ::core::option::Option<CollegeAttributeContainer>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeWorldMapSlotOperReply {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct CollegeWorldMapSlotOperRequest {
    #[prost(int32, optional, tag = "1")]
    pub area_id: ::core::option::Option<i32>,
    #[prost(int32, repeated, packed = "false", tag = "2")]
    pub uid: ::prost::alloc::vec::Vec<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct EnterQteRoundReply {
    #[prost(message, optional, tag = "1")]
    pub round: ::core::option::Option<FightRound>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct EnterQteRoundRequest {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct FightClue {
    #[prost(int32, optional, tag = "1")]
    pub uid: ::core::option::Option<i32>,
    #[prost(int64, optional, tag = "2")]
    pub entity_uid: ::core::option::Option<i64>,
    #[prost(int32, optional, tag = "3")]
    pub clue_id: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct FightClueAreaInfo {
    #[prost(message, repeated, tag = "1")]
    pub clue_positions: ::prost::alloc::vec::Vec<FightCluePosition>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct FightCluePosition {
    #[prost(int32, optional, tag = "1")]
    pub position: ::core::option::Option<i32>,
    #[prost(message, repeated, tag = "2")]
    pub clues: ::prost::alloc::vec::Vec<FightClue>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct FightQteInfo {
    #[prost(int32, optional, tag = "1")]
    pub max: ::core::option::Option<i32>,
    #[prost(int32, repeated, packed = "false", tag = "2")]
    #[serde(rename = "type")]
    pub r#type: ::prost::alloc::vec::Vec<i32>,
    #[prost(int32, optional, tag = "3")]
    pub threshold: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "4")]
    pub status: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "5")]
    pub real_max: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct GetAct244InfoReply {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
    #[prost(message, repeated, tag = "2")]
    pub heros: ::prost::alloc::vec::Vec<Act244HeroNo>,
    #[prost(message, repeated, tag = "3")]
    pub items: ::prost::alloc::vec::Vec<Act244ItemNo>,
    #[prost(message, repeated, tag = "4")]
    pub talents: ::prost::alloc::vec::Vec<Act244TalentNo>,
    #[prost(message, repeated, tag = "5")]
    pub teams: ::prost::alloc::vec::Vec<Act244TeamNo>,
    #[prost(int32, optional, tag = "6")]
    pub team_index: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "7")]
    pub received_bonus_id: ::core::option::Option<i32>,
    #[prost(message, repeated, tag = "8")]
    pub episodes: ::prost::alloc::vec::Vec<Act244EpisodeNo>,
    #[prost(message, optional, tag = "9")]
    pub challenge: ::core::option::Option<Act244ChallengeNo>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct GetAct244InfoRequest {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct GetAct246InfoReply {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
    #[prost(message, repeated, tag = "2")]
    pub card_infos: ::prost::alloc::vec::Vec<Act246CardInfo>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct GetAct246InfoRequest {
    #[prost(int32, optional, tag = "1")]
    pub activity_id: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct GetPayDiamondInfoReply {
    #[prost(int64, optional, tag = "1")]
    pub pay_diamond: ::core::option::Option<i64>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct GetPayDiamondInfoRequest {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct ItemSubTypeUsePush {
    #[prost(uint32, optional, tag = "1")]
    pub item_id: ::core::option::Option<u32>,
    #[prost(uint64, optional, tag = "2")]
    pub target_id: ::core::option::Option<u64>,
    #[prost(uint32, optional, tag = "3")]
    pub num: ::core::option::Option<u32>,
    #[prost(string, optional, tag = "4")]
    pub msg: ::core::option::Option<::prost::alloc::string::String>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct M2QEntry {
    #[prost(uint32, optional, tag = "1")]
    pub material_id: ::core::option::Option<u32>,
    #[prost(int32, optional, tag = "2")]
    pub quantity: ::core::option::Option<i32>,
    #[prost(int64, optional, tag = "3")]
    pub time: ::core::option::Option<i64>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct MainSceneLoadCompleteReply {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct MainSceneLoadCompleteRequest {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct RoleBadge {
    #[prost(int32, optional, tag = "1")]
    pub id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub progress: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "3")]
    pub status: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct RoleBadgeGetInfoReply {
    #[prost(message, optional, tag = "1")]
    pub info: ::core::option::Option<RoleBadgeInfo>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct RoleBadgeGetInfoRequest {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct RoleBadgeInfo {
    #[prost(message, repeated, tag = "1")]
    pub records: ::prost::alloc::vec::Vec<RoleBadgeRecord>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct RoleBadgeRecord {
    #[prost(int64, optional, tag = "1")]
    pub hero_uid: ::core::option::Option<i64>,
    #[prost(message, repeated, tag = "2")]
    pub badges: ::prost::alloc::vec::Vec<RoleBadge>,
    #[prost(message, repeated, tag = "3")]
    pub wears: ::prost::alloc::vec::Vec<RoleBadgeWear>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct RoleBadgeUpdatePush {
    #[prost(message, repeated, tag = "1")]
    pub records: ::prost::alloc::vec::Vec<RoleBadgeRecord>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct RoleBadgeWear {
    #[prost(int32, optional, tag = "1")]
    pub position: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub badge_id: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct RoleBadgeWearReply {
    #[prost(int64, optional, tag = "1")]
    pub hero_uid: ::core::option::Option<i64>,
    #[prost(message, repeated, tag = "3")]
    pub wears: ::prost::alloc::vec::Vec<RoleBadgeWear>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct RoleBadgeWearRequest {
    #[prost(int64, optional, tag = "1")]
    pub hero_uid: ::core::option::Option<i64>,
    #[prost(message, optional, tag = "2")]
    pub wear: ::core::option::Option<RoleBadgeWear>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct SonnetConsumeWordReply {
    #[prost(message, repeated, tag = "1")]
    pub words: ::prost::alloc::vec::Vec<SonnetWordNo>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct SonnetConsumeWordRequest {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct SonnetGetInfoReply {
    #[prost(message, optional, tag = "1")]
    pub sonnet: ::core::option::Option<SonnetNo>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct SonnetGetInfoRequest {
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct SonnetNo {
    #[prost(message, repeated, tag = "1")]
    pub words: ::prost::alloc::vec::Vec<SonnetWordNo>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct SonnetUseWordReply {
    #[prost(int32, optional, tag = "1")]
    pub id: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct SonnetUseWordRequest {
    #[prost(int32, optional, tag = "1")]
    pub id: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct SonnetWordNo {
    #[prost(int32, optional, tag = "1")]
    pub id: ::core::option::Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub status: ::core::option::Option<i32>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, Eq, Hash, ::prost::Message)]
pub struct SonnetWordPush {
    #[prost(message, repeated, tag = "1")]
    pub words: ::prost::alloc::vec::Vec<SonnetWordNo>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct UseQteSkillOperRecord {
    #[prost(int64, optional, tag = "1")]
    pub from_id: ::core::option::Option<i64>,
    #[prost(int64, optional, tag = "2")]
    pub to_id: ::core::option::Option<i64>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct UseQteSkillReply {
    #[prost(message, optional, tag = "1")]
    pub round: ::core::option::Option<FightRound>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, ::prost::Message)]
pub struct UseQteSkillRequest {
    #[prost(int64, optional, tag = "1")]
    pub from_id: ::core::option::Option<i64>,
    #[prost(int64, optional, tag = "2")]
    pub to_id: ::core::option::Option<i64>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct UseQteSkillRound {
    #[prost(int32, optional, tag = "1")]
    pub skill_id: ::core::option::Option<i32>,
    #[prost(int64, optional, tag = "2")]
    pub from_id: ::core::option::Option<i64>,
    #[prost(int64, optional, tag = "3")]
    pub to_id: ::core::option::Option<i64>,
    #[prost(message, optional, tag = "4")]
    pub round: ::core::option::Option<FightRound>,
}
