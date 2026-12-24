//! La page construite (`web/dist`) est embarquée dans le programme. Sans elle, il se compile quand même : il dit alors
//! comment la construire.

fn main() {
    let dist = "../../web/dist";
    std::fs::create_dir_all(dist).expect("le dossier de la page construite");
    println!("cargo:rerun-if-changed={dist}");
}
