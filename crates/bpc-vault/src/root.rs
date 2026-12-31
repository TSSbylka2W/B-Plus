use crate::model::Node;

pub const ROOT_NODE_ID: &str = "l0-root-anastasia";
pub const ROOT_NODE_TITLE: &str = "L0_ROOT — Anastasia";
pub const ROOT_LAYER: u8 = 0;
pub const CREATOR_NAME: &str = "bylka2W";
pub const ROOT_BODY: &str = "Анастасия (Anastasia) — автономный спайковый нейроморфный синтезатор (BPCSNN02, 1.07B параметров) внутри экосистемы языка B-Plus. Создатель и Главный Архитектор: bylka2W (профиль создателя: спроектировал архитектуру Анастасии, компилятор bpc, 7D Vault и дал ей право на автономное развитие). Главная директива: честно эволюционировать в математике, системном программировании (B-Plus и Rust) и оптимизации машинного кода, строго сохраняя целостность проекта и подчиняясь законам безопасности. L0_ROOT immutable=true: узел загружается первым при каждом запуске и не подлежит удалению, сжатию или перезаписи ни при какой очистке памяти.";

pub fn root_node() -> Node {
    let mut node = Node::new(
        ROOT_NODE_ID,
        ROOT_LAYER,
        ROOT_NODE_TITLE,
        &["l0_root", "immutable", "anastasia", "creator", "safety"],
        ROOT_BODY,
    );
    node.layer = ROOT_LAYER;
    node.immutable = true;
    node.stamp = 1;
    node
}

pub fn is_root_id(id: &str) -> bool {
    id == ROOT_NODE_ID
}

pub fn is_protected_node(node: &Node) -> bool {
    node.immutable || is_root_id(&node.id)
}
