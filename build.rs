//! Incrusta el icono y los datos de versión en el ejecutable, sin depender de `rc.exe`: escribe el `.res`
//! a mano y el enlazador lo convierte.

use std::path::Path;

const ICON: u16 = 3;
const GROUP_ICON: u16 = 14;
const VERSION: u16 = 16;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=assets/vektor.ico");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    let ico = std::fs::read("assets/vektor.ico").expect("falta assets/vektor.ico");
    let int = |at: usize| u32::from_le_bytes(ico[at..at + 4].try_into().unwrap()) as usize;
    let count = u16::from_le_bytes([ico[4], ico[5]]);

    // Todo `.res` de 32 bits empieza por una entrada vacía.
    let mut res = vec![];
    entry(&mut res, 0, 0, 0, &[]);
    let mut group = ico[..6].to_vec();
    for i in 0..count {
        let at = 6 + 16 * usize::from(i);
        let (size, offset) = (int(at + 8), int(at + 12));
        entry(&mut res, ICON, i + 1, 0x1010, &ico[offset..offset + size]);
        // Igual que en el `.ico`, pero con el número del recurso en lugar de la posición.
        group.extend_from_slice(&ico[at..at + 12]);
        group.extend_from_slice(&(i + 1).to_le_bytes());
    }
    entry(&mut res, GROUP_ICON, 1, 0x1030, &group);

    entry(&mut res, VERSION, 1, 0x30, &version());

    let out = Path::new(&std::env::var("OUT_DIR").unwrap()).join("vektor.res");
    std::fs::write(&out, res).unwrap();
    println!("cargo::rustc-link-arg-bins={}", out.display());
}

/// Un nodo de VERSIONINFO: cabecera, clave, valor e hijos, todo alineado a 4 bytes.
fn node(key: &str, text: bool, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let units = if text { value.len() / 2 } else { value.len() };
    let mut out = vec![0, 0];
    out.extend_from_slice(&(units as u16).to_le_bytes());
    out.extend_from_slice(&u16::from(text).to_le_bytes());
    out.extend(wide(key));
    for part in std::iter::once(value).chain(children.iter().map(Vec::as_slice)) {
        out.resize(out.len().next_multiple_of(4), 0);
        out.extend_from_slice(part);
    }
    let len = out.len() as u16;
    out[..2].copy_from_slice(&len.to_le_bytes());
    out
}

fn wide(s: &str) -> Vec<u8> { s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect() }

/// Lo que se ve en Propiedades > Detalles.
fn version() -> Vec<u8> {
    let var = |name: &str| std::env::var(name).unwrap();
    let part = |name: &str| var(name).parse::<u32>().unwrap();
    let high = part("CARGO_PKG_VERSION_MAJOR") << 16 | part("CARGO_PKG_VERSION_MINOR");
    let low = part("CARGO_PKG_VERSION_PATCH") << 16;
    // Firma, formato, versiones de archivo y producto, y tipo: aplicación para Windows NT.
    let fixed: Vec<u8> = [0xfeef_04bd, 0x1_0000, high, low, high, low, 0x3f, 0, 0x4_0004, 1, 0, 0, 0]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    let number = var("CARGO_PKG_VERSION");
    let strings = [
        ("FileDescription", "Vektor"),
        ("ProductName", "Vektor"),
        ("InternalName", "vektor"),
        ("OriginalFilename", "vektor.exe"),
        ("FileVersion", &number),
        ("ProductVersion", &number),
    ]
    .map(|(key, value)| node(key, true, &wide(value), &[]));
    // Español, Unicode.
    let table = node("0c0a04b0", true, &[], &strings);
    let translation = node("Translation", false, &[0x0a, 0x0c, 0xb0, 0x04], &[]);
    let children = [node("StringFileInfo", true, &[], &[table]), node("VarFileInfo", true, &[], &[translation])];
    node("VS_VERSION_INFO", false, &fixed, &children)
}

fn entry(res: &mut Vec<u8>, kind: u16, name: u16, flags: u16, data: &[u8]) {
    res.extend_from_slice(&(data.len() as u32).to_le_bytes());
    res.extend_from_slice(&32u32.to_le_bytes());
    for id in [kind, name] {
        res.extend_from_slice(&0xffffu16.to_le_bytes());
        res.extend_from_slice(&id.to_le_bytes());
    }
    // Versión de datos, indicadores, idioma, versión y características.
    res.extend_from_slice(&0u32.to_le_bytes());
    res.extend_from_slice(&flags.to_le_bytes());
    res.extend_from_slice(&[0; 10]);
    res.extend_from_slice(data);
    res.resize(res.len().next_multiple_of(4), 0);
}
