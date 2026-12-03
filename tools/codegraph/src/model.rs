use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;
use chrono::{DateTime, Utc};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum EntityType {
    // 核心领域实体
    Service,
    CoreModule,
    DomainModel,
    PlatformAdapter,
    
    // 技术实体
    ApiEndpoint,
    Event,
    Dto,
    Config,
    
    // 迁移实体
    GoSource,
    RustTarget,
    MigrationRule,
    CompatibilityLayer,
    
    // 其他实体
    File,
    Directory,
    Test,
    Documentation,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum RelationType {
    // 结构关系
    Implements,
    Extends,
    DependsOn,
    Composes,
    
    // 迁移关系
    MigratedFrom,
    EquivalentTo,
    PlatformVariant,
    AdapterFor,
    
    // 调用关系
    Calls,
    Emits,
    Handles,
    Validates,
    
    // 数据流关系
    Produces,
    Consumes,
    Transforms,
    
    // 其他关系
    Contains,
    References,
    Tests,
    Documents,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entity {
    pub id: Uuid,
    pub entity_type: EntityType,
    pub name: String,
    pub namespace: Option<String>,
    pub location: Option<Location>,
    pub attributes: HashMap<String, serde_json::Value>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Location {
    pub file_path: String,
    pub line_start: Option<usize>,
    pub line_end: Option<usize>,
    pub column_start: Option<usize>,
    pub column_end: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Relation {
    pub id: Uuid,
    pub relation_type: RelationType,
    pub source_id: Uuid,
    pub target_id: Uuid,
    pub attributes: HashMap<String, serde_json::Value>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeGraph {
    pub entities: HashMap<Uuid, Entity>,
    pub relations: Vec<Relation>,
    pub metadata: GraphMetadata,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphMetadata {
    pub version: String,
    pub project_name: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub source_language: String,
    pub target_language: String,
    pub statistics: GraphStatistics,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphStatistics {
    pub total_entities: usize,
    pub entities_by_type: HashMap<EntityType, usize>,
    pub total_relations: usize,
    pub relations_by_type: HashMap<RelationType, usize>,
    pub migration_progress: MigrationProgress,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationProgress {
    pub total_go_sources: usize,
    pub migrated_to_rust: usize,
    pub migration_rate: f32,
    pub services_migrated: usize,
    pub services_total: usize,
    pub endpoints_migrated: usize,
    pub endpoints_total: usize,
}

impl Entity {
    pub fn new(entity_type: EntityType, name: String) -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::new_v4(),
            entity_type,
            name,
            namespace: None,
            location: None,
            attributes: HashMap::new(),
            created_at: now,
            updated_at: now,
        }
    }
    
    pub fn with_namespace(mut self, namespace: String) -> Self {
        self.namespace = Some(namespace);
        self
    }
    
    pub fn with_location(mut self, location: Location) -> Self {
        self.location = Some(location);
        self
    }
    
    pub fn with_attribute(mut self, key: String, value: serde_json::Value) -> Self {
        self.attributes.insert(key, value);
        self
    }
    
    pub fn get_attribute<T>(&self, key: &str) -> Option<T>
    where
        T: for<'de> Deserialize<'de>,
    {
        self.attributes.get(key).and_then(|v| serde_json::from_value(v.clone()).ok())
    }
}

impl Relation {
    pub fn new(relation_type: RelationType, source_id: Uuid, target_id: Uuid) -> Self {
        Self {
            id: Uuid::new_v4(),
            relation_type,
            source_id,
            target_id,
            attributes: HashMap::new(),
            created_at: Utc::now(),
        }
    }
    
    pub fn with_attribute(mut self, key: String, value: serde_json::Value) -> Self {
        self.attributes.insert(key, value);
        self
    }
}

impl CodeGraph {
    pub fn new(project_name: String) -> Self {
        let now = Utc::now();
        Self {
            entities: HashMap::new(),
            relations: Vec::new(),
            metadata: GraphMetadata {
                version: "1.0".to_string(),
                project_name,
                created_at: now,
                updated_at: now,
                source_language: "Go".to_string(),
                target_language: "Rust".to_string(),
                statistics: GraphStatistics {
                    total_entities: 0,
                    entities_by_type: HashMap::new(),
                    total_relations: 0,
                    relations_by_type: HashMap::new(),
                    migration_progress: MigrationProgress {
                        total_go_sources: 0,
                        migrated_to_rust: 0,
                        migration_rate: 0.0,
                        services_migrated: 0,
                        services_total: 0,
                        endpoints_migrated: 0,
                        endpoints_total: 0,
                    },
                },
            },
        }
    }
    
    pub fn add_entity(&mut self, entity: Entity) -> Uuid {
        let id = entity.id;
        self.entities.insert(id, entity);
        self.update_statistics();
        id
    }
    
    pub fn add_relation(&mut self, relation: Relation) -> Uuid {
        let id = relation.id;
        self.relations.push(relation);
        self.update_statistics();
        id
    }
    
    pub fn find_entity_by_name(&self, name: &str) -> Option<&Entity> {
        self.entities.values().find(|e| e.name == name)
    }
    
    pub fn find_entities_by_type(&self, entity_type: EntityType) -> Vec<&Entity> {
        self.entities.values()
            .filter(|e| e.entity_type == entity_type)
            .collect()
    }
    
    pub fn find_relations(&self, source_id: Uuid, relation_type: Option<RelationType>) -> Vec<&Relation> {
        self.relations.iter()
            .filter(|r| r.source_id == source_id)
            .filter(|r| relation_type.map_or(true, |rt| r.relation_type == rt))
            .collect()
    }
    
    pub fn update_statistics(&mut self) {
        let total_entities = self.entities.len();
        
        let mut entities_by_type = HashMap::new();
        for entity in self.entities.values() {
            *entities_by_type.entry(entity.entity_type.clone()).or_insert(0) += 1;
        }
        
        let total_relations = self.relations.len();
        
        let mut relations_by_type = HashMap::new();
        for relation in &self.relations {
            *relations_by_type.entry(relation.relation_type.clone()).or_insert(0) += 1;
        }
        
        // 计算迁移进度
        let go_sources = self.find_entities_by_type(EntityType::GoSource).len();
        let rust_targets = self.find_entities_by_type(EntityType::RustTarget).len();
        let migration_rate = if go_sources > 0 {
            rust_targets as f32 / go_sources as f32
        } else {
            0.0
        };
        
        // 服务迁移进度
        let services = self.find_entities_by_type(EntityType::Service);
        let services_total = services.len();
        let services_migrated = services.iter()
            .filter(|s| s.get_attribute::<bool>("migrated").unwrap_or(false))
            .count();
        
        // 端点迁移进度
        let endpoints = self.find_entities_by_type(EntityType::ApiEndpoint);
        let endpoints_total = endpoints.len();
        let endpoints_migrated = endpoints.iter()
            .filter(|e| e.get_attribute::<bool>("implemented").unwrap_or(false))
            .count();
        
        self.metadata.statistics = GraphStatistics {
            total_entities,
            entities_by_type,
            total_relations,
            relations_by_type,
            migration_progress: MigrationProgress {
                total_go_sources: go_sources,
                migrated_to_rust: rust_targets,
                migration_rate,
                services_migrated,
                services_total,
                endpoints_migrated,
                endpoints_total,
            },
        };
        
        self.metadata.updated_at = Utc::now();
    }
}