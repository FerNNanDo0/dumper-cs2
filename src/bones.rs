//! Descoberta heuristica limitada; nunca importa 0x80 como valor de reserva.
//! Exige identidade reciproca, tres jogadores vivos, tres snapshots e movimento.
//! Resultado e candidato, nao prova semantica do layout; approved_for_import fica false.
use crate::{discover::Finding, memory::Process};
use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};
fn ptr(p: &Process, a: usize) -> Option<usize> {
    let n = u64::from_le_bytes(p.read(a, 8)?.try_into().ok()?) as usize;
    (0x10000..0x0000_8000_0000_0000).contains(&n).then_some(n)
}
fn vector(b: &[u8]) -> Option<[f32; 3]> {
    let mut v = [0.0; 3];
    for i in 0..3 {
        v[i] = f32::from_le_bytes(b.get(i * 4..i * 4 + 4)?.try_into().ok()?);
        if !v[i].is_finite() || v[i].abs() >= 100000.0 {
            return None;
        }
    }
    Some(v)
}
fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}
#[derive(Clone, Copy)]
struct Layout {
    table: usize,
    stride: usize,
    member: usize,
    field: usize,
}
fn resolve(p: &Process, system: usize, handle: u32, l: Layout) -> Option<usize> {
    if handle == 0 || handle == u32::MAX || handle & 0x7fff == 0 {
        return None;
    }
    let index = (handle & 0x7fff) as usize;
    let chunk = ptr(p, system + l.table + 8 * (index >> 9))?;
    ptr(p, chunk + l.stride * (index & 511) + l.member)
}
struct Target {
    controller: usize,
    pawn: usize,
    forward: u32,
    backward: u32,
}
struct Offsets {
    scene: usize,
    model: usize,
    origin: usize,
    health: usize,
    back: usize,
}
fn pose(
    p: &Process,
    t: &Target,
    o: &Offsets,
    offset: usize,
    system: usize,
    l: Layout,
) -> Option<Vec<[f32; 3]>> {
    if p.u32(t.controller + l.field)? != t.forward
        || p.u32(t.pawn + o.back)? != t.backward
        || resolve(p, system, t.forward, l)? != t.pawn
        || resolve(p, system, t.backward, l)? != t.controller
    {
        return None;
    }
    let hp = p.u32(t.pawn + o.health)?;
    if hp == 0 || hp > 100 {
        return None;
    }
    let origin = vector(&p.read(t.pawn + o.origin, 12)?)?;
    let scene = ptr(p, t.pawn + o.scene)?;
    let bones = ptr(p, scene + o.model + offset)?;
    let raw = p.read(bones, 23 * 32)?;
    if ptr(p, t.pawn + o.scene)? != scene || ptr(p, scene + o.model + offset)? != bones {
        return None;
    }
    let ids = [7, 6, 4, 1, 9, 10, 11, 13, 14, 15, 17, 18, 19, 20, 21, 22];
    let mut points = Vec::new();
    for id in ids {
        let v = vector(&raw[id * 32..id * 32 + 12])?;
        if distance(v, origin) > 160.0 {
            return None;
        }
        // Quaternion nao degenerado; valida o stride CTransform usado pelo consumidor.
        let mut norm = 0.0;
        for k in 0..4 {
            let q = f32::from_le_bytes(
                raw[id * 32 + 16 + k * 4..id * 32 + 20 + k * 4]
                    .try_into()
                    .ok()?,
            );
            if !q.is_finite() {
                return None;
            }
            norm += q * q;
        }
        if !(0.8..=1.2).contains(&norm) {
            return None;
        }
        points.push(v);
    }
    for (a, b) in [
        (0, 1),
        (1, 2),
        (2, 3),
        (4, 5),
        (5, 6),
        (7, 8),
        (8, 9),
        (3, 10),
        (10, 11),
        (11, 12),
        (3, 13),
        (13, 14),
        (14, 15),
        (4, 7),
    ] {
        if !(0.5..=55.0).contains(&distance(points[a], points[b])) {
            return None;
        }
    }
    if !(15.0..=85.0).contains(&distance(points[0], points[3])) {
        return None;
    }
    Some(points)
}
pub fn discover(p: &Process, base: usize, results: &[Finding]) -> Finding {
    let outcome = find(p, base, results);
    let (value, detail) = match outcome {
        Ok((n, players)) => (
            Some(n),
            format!(
                "Candidato unico em {players} jogadores, 3 instantes e movimento observado. Perfil CTransform32; requer confirmacao no jogo."
            ),
        ),
        Err(e) => (None, e),
    };
    Finding {
        module: "client.dll",
        name: "m_boneArray",
        value,
        method: "heuristica_multiplas_poses",
        detail,
    }
}
fn find(p: &Process, base: usize, results: &[Finding]) -> Result<(usize, usize), String> {
    let get = |name: &str| {
        results
            .iter()
            .find(|r| r.name == name)
            .and_then(|r| r.value)
            .ok_or(format!("Dependencia ausente: {name}"))
    };
    let system = ptr(p, base + get("dwEntityList")?).ok_or("Lista indisponivel")?;
    let controller =
        ptr(p, base + get("dwLocalPlayerController")?).ok_or("Controller local indisponivel")?;
    let pawn = ptr(p, base + get("dwLocalPlayerPawn")?)
        .ok_or("Entre vivo numa partida para coletar poses")?;
    let o = Offsets {
        scene: get("m_pGameSceneNode")?,
        model: get("m_modelState")?,
        origin: get("m_vOldOrigin")?,
        health: get("m_iHealth")?,
        back: get("m_hController")?,
    };
    let backward = p
        .u32(pawn + o.back)
        .ok_or("Handle de retorno indisponivel")?;
    let forward_fields = [get("m_hPlayerPawn")?, get("m_hPawnBase")?];
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut chosen: Option<Layout> = None;
    for table in (0..=0x40).step_by(8) {
        for stride in (8..=0x100).step_by(8) {
            for member in (0..stride).step_by(8) {
                if Instant::now() > deadline {
                    return Err("Limite de tempo na calibracao".into());
                }
                for field in forward_fields {
                    let Some(forward) = p.u32(controller + field) else {
                        continue;
                    };
                    let l = Layout {
                        table,
                        stride,
                        member,
                        field,
                    };
                    if resolve(p, system, forward, l) != Some(pawn)
                        || resolve(p, system, backward, l) != Some(controller)
                    {
                        continue;
                    }
                    if let Some(old) = chosen {
                        if (old.table, old.stride, old.member) != (table, stride, member) {
                            return Err("Layout de entidades ambiguo".into());
                        }
                    } else {
                        chosen = Some(l)
                    }
                    break;
                }
            }
        }
    }
    let l = chosen.ok_or("Vinculos locais nao confirmados; entre vivo numa partida")?;
    let mut players = Vec::new();
    let mut seen = BTreeSet::new();
    'chunks: for c in 0..64 {
        if Instant::now() > deadline {
            return Err("Limite de tempo na coleta".into());
        }
        let Some(chunk) = ptr(p, system + l.table + c * 8) else {
            continue;
        };
        let Some(block) = p.read(chunk, l.stride * 512) else {
            continue;
        };
        for i in 0..512 {
            let at = i * l.stride + l.member;
            let ctrl = u64::from_le_bytes(block[at..at + 8].try_into().unwrap()) as usize;
            if !(0x10000..0x0000_8000_0000_0000).contains(&ctrl) {
                continue;
            }
            let Some(f) = p.u32(ctrl + l.field) else {
                continue;
            };
            let Some(pawn) = resolve(p, system, f, l) else {
                continue;
            };
            let Some(back) = p.u32(pawn + o.back) else {
                continue;
            };
            if resolve(p, system, back, l) != Some(ctrl)
                || !p.u32(pawn + o.health).is_some_and(|h| h > 0 && h <= 100)
                || !seen.insert(pawn)
            {
                continue;
            }
            players.push(Target {
                controller: ctrl,
                pawn,
                forward: f,
                backward: back,
            });
            if players.len() == 8 {
                break 'chunks;
            }
        }
    }
    if players.len() < 3 {
        return Err(format!(
            "Somente {} jogadores vivos; exige pelo menos 3",
            players.len()
        ));
    }
    // Limite deliberado do perfil: ponteiros alinhados dentro dos primeiros 512 bytes.
    // Nao afirma conhecer o tamanho real de CModelState; filtro de poses evita aceitar
    // qualquer ponteiro legivel como osso. Mudancas fora da janela exigem revisao.
    let mut candidates = Vec::new();
    for offset in (8..0x200).step_by(8) {
        if Instant::now() > deadline {
            return Err("Limite de tempo na busca de ossos".into());
        }
        let snapshots: Vec<_> = players
            .iter()
            .enumerate()
            .filter_map(|(i, t)| pose(p, t, &o, offset, system, l).map(|points| (i, points)))
            .collect();
        if snapshots.len() >= 3 {
            candidates.push((offset, snapshots, false))
        }
    }
    for _ in 0..2 {
        std::thread::sleep(Duration::from_millis(250));
        candidates.retain_mut(|(offset, previous, moved)| {
            for (index, points) in previous.iter_mut() {
                let Some(next) = pose(p, &players[*index], &o, *offset, system, l) else {
                    return false;
                };
                if points
                    .iter()
                    .zip(&next)
                    .any(|(&a, &b)| distance(a, b) > 0.5)
                {
                    *moved = true
                }
                *points = next;
            }
            true
        });
    }
    candidates.retain(|c| c.2);
    if candidates.len() != 1 {
        return Err(format!(
            "{} candidatos com poses consistentes e movimento; repita em partida ativa. Nenhum fallback usado.",
            candidates.len()
        ));
    }
    Ok((candidates[0].0, candidates[0].1.len()))
}
