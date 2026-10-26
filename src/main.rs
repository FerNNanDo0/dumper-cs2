//! CLI local: coleta uma vez, publica somente relatorio de candidatos. Nunca modifica o Omtrix.
#![cfg_attr(not(all(windows, target_pointer_width = "64")), allow(dead_code))]
#[cfg(not(all(windows, target_pointer_width = "64")))]
compile_error!("Este projeto exige Windows x64.");
mod bones;
mod discover;
mod memory;
use std::{
    fs,
    io::Write,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};
fn quoted(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < ' ' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
fn run() -> Result<bool, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "Omtrix Dumper 0.4.0\nUso: omtrix-dumper.exe [--output PASTA]\nSomente leitura. Abra o CS2 antes de executar.\nGera pasta exclusiva com report.json e report.txt; nunca publica no servidor.\nSaida padrao: pasta output ao lado do executavel, independente da pasta do terminal.\nSaida 0: campos descobertos; 2: parcial/revisao; 1: erro.\nOssos: exige 3 jogadores vivos e movimento; candidato ambiguo fica ausente.\nRecuo: busca o ponteiro no pawn e campos na classe CCSPlayer_AimPunchServices; ausencias permanecem null.\nSensibilidade: assinatura RIP e layout de referencia com amostra plausivel, sem aprovacao automatica."
        );
        return Ok(true);
    }
    let root = match args.as_slice() {
        [] => std::env::current_exe()
            .map_err(|e| format!("Nao foi possivel localizar o executavel: {e}"))?
            .parent()
            .ok_or("Executavel sem pasta de origem")?
            .join("output"),
        [key, path] if key == "--output" => PathBuf::from(path),
        _ => return Err("Argumentos invalidos. Use --help.".into()),
    };
    println!("Pasta de saida: {}", root.display());
    let p = memory::Process::open()?;
    println!("CS2 PID {}. Acesso: READ | QUERY_INFORMATION.", p.pid);
    let modules = p.modules()?;
    let find = |name: &str| {
        modules
            .iter()
            .find(|m| m.name.eq_ignore_ascii_case(name))
            .cloned()
            .ok_or(format!("Modulo ausente: {name}"))
    };
    let client = p.image(&find("client.dll")?)?;
    let engine = p.image(&find("engine2.dll")?)?;
    println!("Examinando assinaturas e descritores; nenhum valor antigo sera usado como reserva.");
    let (mut results, build) = discover::globals(&client, &engine, &p);
    results.extend(discover::schemas(&p, &client));
    println!("Validando candidato de ossos em multiplas poses; aguarde em partida ativa.");
    results.push(bones::discover(&p, client.module.base, &results));
    // Mudanca de processo/modulo durante leitura invalida todos os candidatos.
    let after = p.modules()?;
    if !p.alive()
        || [&client, &engine].iter().any(|i| {
            !after.iter().any(|m| {
                m.name.eq_ignore_ascii_case(&i.module.name)
                    && m.base == i.module.base
                    && m.size == i.module.size
            })
        })
    {
        return Err("Processo ou modulos mudaram durante coleta; relatorio descartado.".into());
    }
    let found = results.iter().filter(|r| r.value.is_some()).count();
    let complete = found == results.len() && build.is_some();
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_millis();
    fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let folder = root.join(format!("scan-{stamp}-{}", std::process::id()));
    fs::create_dir(&folder).map_err(|e| e.to_string())?;
    let fields = results
        .iter()
        .map(|r| {
            format!(
                "    {{\"module\":{},\"name\":{},\"value\":{},\"method\":{},\"detail\":{}}}",
                quoted(r.module),
                quoted(r.name),
                r.value.map(|n| n.to_string()).unwrap_or("null".into()),
                quoted(r.method),
                quoted(&r.detail)
            )
        })
        .collect::<Vec<_>>()
        .join(",\n");
    let json = format!(
        "{{\n  \"format_version\":1,\n  \"profile\":\"omtrix-aimpunch-service-v4\",\n  \"build_number\":{},\n  \"unix_ms\":{},\n  \"pid\":{},\n  \"complete\":{},\n  \"approved_for_import\":false,\n  \"fields\":[\n{}\n  ]\n}}\n",
        build.map(|n| n.to_string()).unwrap_or("null".into()),
        stamp,
        p.pid,
        complete,
        fields
    );
    let mut text = format!(
        "OMTRIX DUMPER - SOMENTE LEITURA\nBuild: {build:?}\nEncontrados: {found}/{}\nNao aprovado para importacao automatica.\n\n",
        results.len()
    );
    for r in &results {
        let value = r
            .value
            .map(|n| format!("0x{n:X}"))
            .unwrap_or("AUSENTE".into());
        text.push_str(&format!(
            "{} / {} = {} [{}]\n  {}\n",
            r.module, r.name, value, r.method, r.detail
        ));
    }
    for (name, body) in [("report.json", json), ("report.txt", text)] {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(folder.join(name))
            .map_err(|e| e.to_string())?;
        file.write_all(body.as_bytes())
            .and_then(|_| file.sync_all())
            .map_err(|e| e.to_string())?;
    }
    println!(
        "Relatorios: {}\nEncontrados: {found}/{}. Requer revisao antes de usar.",
        folder.display(),
        results.len()
    );
    Ok(complete)
}
fn main() {
    match run() {
        Ok(true) => {}
        Ok(false) => std::process::exit(2),
        Err(e) => {
            eprintln!("ERRO: {e}");
            std::process::exit(1)
        }
    }
}
