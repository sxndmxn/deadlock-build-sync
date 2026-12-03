#[derive(Clone, Eq, PartialEq, prost::Message)]
pub struct ItemModification {
    #[prost(uint64, optional, tag = "1")]
    pub item_id: Option<u64>,
    #[prost(string, optional, tag = "2")]
    pub annotation: Option<String>,
    #[prost(uint32, optional, tag = "3")]
    pub required_flex_slots: Option<u32>,
    #[prost(uint32, optional, tag = "4")]
    pub sell_priority: Option<u32>,
    #[prost(uint64, optional, tag = "5")]
    pub imbue_target_ability_id: Option<u64>,
}

#[derive(Clone, PartialEq, prost::Message)]
pub struct Category {
    #[prost(message, repeated, tag = "1")]
    pub items: Vec<ItemModification>,
    #[prost(string, optional, tag = "2")]
    pub name: Option<String>,
    #[prost(string, optional, tag = "3")]
    pub description: Option<String>,
    #[prost(float, optional, tag = "4")]
    pub width: Option<f32>,
    #[prost(float, optional, tag = "5")]
    pub height: Option<f32>,
    #[prost(bool, optional, tag = "6")]
    pub optional: Option<bool>,
}

#[derive(Clone, Eq, PartialEq, prost::Message)]
pub struct AbilityPurchase {
    #[prost(uint64, optional, tag = "1")]
    pub ability_id: Option<u64>,
    #[prost(uint32, optional, tag = "2")]
    pub currency_type: Option<u32>,
    #[prost(int64, optional, tag = "3")]
    pub delta: Option<i64>,
    #[prost(string, optional, tag = "4")]
    pub annotation: Option<String>,
}

#[derive(Clone, Eq, PartialEq, prost::Message)]
pub struct AbilityOrder {
    #[prost(message, repeated, tag = "1")]
    pub purchases: Vec<AbilityPurchase>,
}

#[derive(Clone, PartialEq, prost::Message)]
pub struct Details {
    #[prost(message, repeated, tag = "1")]
    pub categories: Vec<Category>,
    #[prost(message, optional, tag = "2")]
    pub abilities: Option<AbilityOrder>,
}

#[derive(Clone, PartialEq, prost::Message)]
pub struct HeroBuild {
    #[prost(uint64, optional, tag = "1")]
    pub build_id: Option<u64>,
    #[prost(uint64, optional, tag = "2")]
    pub hero_id: Option<u64>,
    #[prost(uint64, optional, tag = "3")]
    pub author_account_id: Option<u64>,
    #[prost(uint64, optional, tag = "4")]
    pub timestamp: Option<u64>,
    #[prost(string, optional, tag = "5")]
    pub name: Option<String>,
    #[prost(string, optional, tag = "6")]
    pub description: Option<String>,
    #[prost(uint64, optional, tag = "7")]
    pub update_timestamp: Option<u64>,
    #[prost(uint64, optional, tag = "8")]
    pub version: Option<u64>,
    #[prost(uint64, optional, tag = "9")]
    pub source_build_id: Option<u64>,
    #[prost(message, optional, tag = "10")]
    pub details: Option<Details>,
    #[prost(uint64, repeated, packed = "false", tag = "11")]
    pub tag_ids: Vec<u64>,
    #[prost(bool, optional, tag = "12")]
    pub published: Option<bool>,
}

#[derive(Clone, Eq, PartialEq, prost::Message)]
pub struct Envelope {
    #[prost(bytes = "vec", optional, tag = "1")]
    pub build: Option<Vec<u8>>,
    #[prost(bytes = "vec", optional, tag = "2")]
    pub user_data: Option<Vec<u8>>,
    #[prost(uint64, optional, tag = "3")]
    pub status: Option<u64>,
    #[prost(uint64, optional, tag = "8")]
    pub timestamp: Option<u64>,
}
