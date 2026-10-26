//! Descoberta limitada aos campos do Omtrix. Padroes/layouts: ver THIRD_PARTY_NOTICES.md.
//! Uma assinatura unica e uma validacao estrutural nao provam compatibilidade funcional.
use crate::memory::{Image, Process};
use std::collections::BTreeSet;
pub struct Finding {
    pub module: &'static str,
    pub name: &'static str,
    pub value: Option<usize>,
    pub method: &'static str,
    pub detail: String,
}
fn record(
    module: &'static str,
    name: &'static str,
    result: Result<usize, String>,
    method: &'static str,
) -> Finding {
    match result {
        Ok(v) => Finding {
            module,
            name,
            value: Some(v),
            method,
            detail: "Encontrado; requer verificacao funcional no consumidor.".into(),
        },
        Err(e) => Finding {
            module,
            name,
            value: None,
            method,
            detail: e,
        },
    }
}
/// Wildcard ?? representa um byte. Mais de uma ocorrencia e falha, nunca escolha silenciosa.
fn unique(image: &Image, text: &str) -> Result<usize, String> {
    let pattern: Vec<Option<u8>> = text
        .split_whitespace()
        .map(|s| {
            if s == "??" {
                Ok(None)
            } else {
                u8::from_str_radix(s, 16)
                    .map(Some)
                    .map_err(|_| "Perfil invalido".to_string())
            }
        })
        .collect::<Result<_, _>>()?;
    if pattern.is_empty() {
        return Err("Padrao vazio".into());
    }
    let mut found = None;
    for (start, length) in image.code_ranges()? {
        if length < pattern.len() {
            continue;
        }
        for off in start..=start + length - pattern.len() {
            if let Some(bytes) = image.slice(off, pattern.len()) {
                if pattern
                    .iter()
                    .zip(bytes)
                    .all(|(p, b)| p.is_none_or(|v| v == *b))
                {
                    if found.is_some() {
                        return Err("Padrao ambiguo: mais de uma ocorrencia".into());
                    }
                    found = Some(off);
                }
            }
        }
    }
    found.ok_or("Assinatura nao encontrada nesta build".into())
}
fn rip(image: &Image, pattern: &str, displacement: usize) -> Result<usize, String> {
    let at = unique(image, pattern)? + displacement;
    let signed = i32::from_le_bytes(
        image
            .slice(at, 4)
            .ok_or("Displacement ilegivel")?
            .try_into()
            .unwrap(),
    );
    let rva = (at as i64) + 4 + (signed as i64);
    if rva < 0 || rva as usize >= image.module.size {
        return Err("Destino RIP fora do modulo".into());
    }
    Ok(rva as usize)
}
fn immediate(image: &Image, pattern: &str, off: usize) -> Result<usize, String> {
    let at = unique(image, pattern)? + off;
    let value = image.u32(at).ok_or("Imediato ilegivel")? as usize;
    if value == 0 || value > 0x10000 {
        return Err("Deslocamento fora do limite".into());
    }
    Ok(value)
}
pub fn globals(client: &Image, engine: &Image, process: &Process) -> (Vec<Finding>, Option<u32>) {
    let mut out = Vec::new();
    let entity = rip(client, "48 89 0D ?? ?? ?? ?? E9 ?? ?? ?? ?? CC", 3);
    let system = rip(
        client,
        "48 8B 1D ?? ?? ?? ?? 48 89 1D ?? ?? ?? ?? 4C 63 B3",
        3,
    );
    let entity = match (entity, system) {
        (Ok(a), Ok(b)) if a == b => Ok(a),
        (Ok(_), Ok(_)) => Err("Raizes entityList/gameEntitySystem divergem".into()),
        (Err(e), _) | (_, Err(e)) => Err(e),
    };
    out.push(record(
        "client.dll",
        "dwEntityList",
        entity,
        "duas_assinaturas_RIP",
    ));
    out.push(record(
        "client.dll",
        "dwGameEntitySystem_highestEntityIndex",
        immediate(client, "FF 81 ?? ?? ?? ?? 48 85 D2", 2),
        "imediato",
    ));
    out.push(record(
        "client.dll",
        "dwLocalPlayerController",
        rip(client, "48 8B 05 ?? ?? ?? ?? 41 89 BE", 3),
        "RIP",
    ));
    let pawn = (|| {
        let base = rip(
            client,
            "48 8D 05 ?? ?? ?? ?? C3 CC CC CC CC CC CC CC CC 40 53 56 41 54",
            3,
        )?;
        let delta = immediate(client, "4C 39 B6 ?? ?? ?? ?? 74 ?? 44 88 BE", 3)?;
        let value = base.checked_add(delta).ok_or("Overflow no pawn")?;
        if value + 8 > client.module.size {
            return Err("Pawn fora do modulo".into());
        }
        Ok(value)
    })();
    out.push(record(
        "client.dll",
        "dwLocalPlayerPawn",
        pawn,
        "RIP_mais_imediato",
    ));
    out.push(record(
        "client.dll",
        "dwViewMatrix",
        rip(client, "48 8D 0D ?? ?? ?? ?? 48 C1 E0 06", 3),
        "RIP",
    ));
    // A referencia publica captura RIP + 8: slot que contem o ponteiro da cvar.
    // O valor de sensibilidade e validado separadamente, sem confundir ponteiro e float.
    let sensitivity = rip(client, "48 8D 0D ?? ?? ?? ?? 0F 57 C9 0F 28 F0", 3)
        .and_then(|rva| rva.checked_add(8).filter(|v| v + 8 <= client.module.size)
            .ok_or_else(|| "Slot de sensibilidade fora do modulo".to_string()));
    out.push(record("client.dll", "dwSensitivity", sensitivity.clone(), "RIP_mais_8"));
    let sampled = sensitivity.and_then(|rva| {
        let bytes = process.read(client.module.base + rva, 8).ok_or("Slot da cvar ilegivel")?;
        let pointer = u64::from_le_bytes(bytes.try_into().unwrap()) as usize;
        let address = pointer.checked_add(0x58).ok_or("Overflow da cvar")?;
        let data = process.read(address, 4).ok_or("Valor da cvar ilegivel")?;
        let value = f32::from_le_bytes(data.try_into().unwrap());
        plausible_sensitivity(value)?;
        Ok(value)
    });
    out.push(match sampled {
        Ok(value) => Finding {
            module: "client.dll", name: "dwSensitivity_sensitivity", value: Some(0x58),
            method: "layout_cvar_referencia",
            detail: format!("Layout 0x58 da referencia a2x, nao descoberto por schema; amostra float32={value}. Leitura plausivel nao prova identidade semantica; requer validacao funcional."),
        },
        Err(error) => record("client.dll", "dwSensitivity_sensitivity", Err(error), "layout_cvar_referencia"),
    });
    let build_rva = rip(
        engine,
        "89 05 ?? ?? ?? ?? 48 8D 0D ?? ?? ?? ?? FF 15 ?? ?? ?? ?? 48 8B 0D",
        2,
    );
    let build = build_rva
        .as_ref()
        .ok()
        .and_then(|r| process.u32(engine.module.base + *r))
        .filter(|v| *v > 0 && *v < 10_000_000);
    out.push(record("engine2.dll", "dwBuildNumber", build_rva, "RIP"));
    // Confirma que os alvos ainda sao legiveis. Ponteiros nulos no menu nao invalidam o RVA.
    for item in &mut out {
        let Some(value) = item.value else { continue };
        if item.method == "imediato" || item.name == "dwSensitivity_sensitivity" {
            continue;
        }
        let module = if item.module == "engine2.dll" {
            engine
        } else {
            client
        };
        let n = if item.name == "dwViewMatrix" {
            64
        } else if item.name == "dwBuildNumber" {
            4
        } else {
            8
        };
        if value
            .checked_add(n)
            .is_none_or(|end| end > module.module.size)
            || process.read(module.module.base + value, n).is_none()
        {
            item.value = None;
            item.detail = "Destino nao legivel durante coleta".into();
        } else if item.name == "dwViewMatrix" {
            let data = process
                .read(module.module.base + value, 64)
                .unwrap_or_default();
            if data.len() != 64
                || !data
                    .chunks_exact(4)
                    .all(|b| f32::from_le_bytes(b.try_into().unwrap()).is_finite())
            {
                item.value = None;
                item.detail = "Matriz ilegivel ou nao finita".into();
            }
        }
    }
    (out, build)
}
fn text(process: &Process, image: &Image, address: usize) -> Option<String> {
    if let Some(offset) = address
        .checked_sub(image.module.base)
        .filter(|o| *o < image.module.size)
    {
        let mut out = Vec::new();
        for i in 0..128 {
            let b = *image.slice(offset + i, 1)?.first()?;
            if b == 0 {
                return String::from_utf8(out).ok();
            }
            if !b.is_ascii() || b.is_ascii_control() {
                return None;
            }
            out.push(b)
        }
        None
    } else {
        process.string(address)
    }
}
/// Localiza descritores de classes no client.dll por referencia ao nome exato.
/// Layout revisavel: nome+8, tamanho+0x20, contagem+0x24, campos+0x30; campo ocupa 32 bytes.
fn field(process: &Process, image: &Image, class: &str, name: &str) -> Result<usize, String> {
    let mut needle = class.as_bytes().to_vec();
    needle.push(0);
    let names: BTreeSet<usize> = image
        .data
        .windows(needle.len())
        .enumerate()
        .filter(|(i, b)| *b == needle.as_slice() && image.slice(*i, needle.len()).is_some())
        .map(|(i, _)| image.module.base + i)
        .collect();
    if names.is_empty() {
        return Err(format!("Nome de classe ausente: {class}"));
    }
    let mut values = BTreeSet::new();
    let mut descriptors = 0;
    for off in (8..image.module.size.saturating_sub(0x30)).step_by(8) {
        if !image.ptr(off).is_some_and(|p| names.contains(&p)) {
            continue;
        }
        descriptors += 1;
        if descriptors > 128 {
            return Err("Referencias de classe acima do limite".into());
        }
        let header = off - 8;
        let Some(size) = image
            .u32(header + 0x20)
            .filter(|n| *n > 0 && *n <= 0x100000)
        else {
            continue;
        };
        let Some(count) = image.u16(header + 0x24).filter(|n| *n > 0 && *n <= 2048) else {
            continue;
        };
        let Some(fields) = image.ptr(header + 0x30) else {
            continue;
        };
        let Some(list) = process.read(fields, count as usize * 32) else {
            continue;
        };
        for f in list.chunks_exact(32) {
            let ptr = u64::from_le_bytes(f[0..8].try_into().unwrap()) as usize;
            if text(process, image, ptr).as_deref() != Some(name) {
                continue;
            }
            let offset = i32::from_le_bytes(f[16..20].try_into().unwrap());
            if offset >= 0 && (offset as u32) < size {
                values.insert(offset as usize);
            }
        }
    }
    if values.len() == 1 {
        Ok(*values.first().unwrap())
    } else {
        Err(format!(
            "Campo {class}::{name}: {} valores distintos; requer revisao",
            values.len()
        ))
    }
}
pub fn schemas(process: &Process, image: &Image) -> Vec<Finding> {
    let targets = [
        ("m_iHealth", "C_BaseEntity", "m_iHealth"),
        ("m_iTeamNum", "C_BaseEntity", "m_iTeamNum"),
        ("m_pGameSceneNode", "C_BaseEntity", "m_pGameSceneNode"),
        ("m_vOldOrigin", "C_BasePlayerPawn", "m_vOldOrigin"),
        ("m_hController", "C_BasePlayerPawn", "m_hController"),
        ("m_hPlayerPawn", "CCSPlayerController", "m_hPlayerPawn"),
        ("m_hPawnBase", "CBasePlayerController", "m_hPawn"),
        (
            "m_iszPlayerName",
            "CBasePlayerController",
            "m_iszPlayerName",
        ),
        ("m_modelState", "CSkeletonInstance", "m_modelState"),
        // Nomes exatos: se a build nao expuser o campo, o relatorio conserva null.
        ("m_iShotsFired", "C_CSPlayerPawn", "m_iShotsFired"),
        // Servico separado nas builds atuais: cada deslocamento pertence a sua classe.
        ("m_pAimPunchServices", "C_CSPlayerPawn", "m_pAimPunchServices"),
        ("m_predictableBaseTick", "CCSPlayer_AimPunchServices", "m_predictableBaseTick"),
        ("m_predictableBaseTickInterpAmount", "CCSPlayer_AimPunchServices", "m_predictableBaseTickInterpAmount"),
        ("m_predictableBaseAngle", "CCSPlayer_AimPunchServices", "m_predictableBaseAngle"),
        ("m_predictableBaseAngleVel", "CCSPlayer_AimPunchServices", "m_predictableBaseAngleVel"),
        ("m_unpredictableBaseTick", "CCSPlayer_AimPunchServices", "m_unpredictableBaseTick"),
        ("m_unpredictableBaseAngle", "CCSPlayer_AimPunchServices", "m_unpredictableBaseAngle"),
        ("m_flMouseSensitivity", "C_BasePlayerPawn", "m_flMouseSensitivity"),
        ("m_flFOVSensitivityAdjust", "C_BasePlayerPawn", "m_flFOVSensitivityAdjust"),
    ];
    targets
        .into_iter()
        .map(|(alias, class, name)| {
            let mut finding = record("client.dll", alias, field(process, image, class, name), "schema");
            finding.detail = format!("{class}::{name}. {}", finding.detail);
            finding
        })
        .collect()
}

/// Somente uma validacao de plausibilidade, nao uma prova da identidade da cvar.
fn plausible_sensitivity(value: f32) -> Result<(), String> {
    if value.is_finite() && (0.001..=100.0).contains(&value) { Ok(()) }
    else { Err("Amostra de sensibilidade nao finita ou fora de 0.001..100; layout nao confirmado".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(duplicate: bool, readable: bool) -> Image {
        let mut bytes=vec![0u8;0x3000];
        bytes[..2].copy_from_slice(b"MZ");bytes[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
        bytes[0x84..0x86].copy_from_slice(&0x8664u16.to_le_bytes());
        bytes[0x86..0x88].copy_from_slice(&1u16.to_le_bytes());
        bytes[0x94..0x96].copy_from_slice(&0xf0u16.to_le_bytes());
        let section=0x188;
        bytes[section+8..section+12].copy_from_slice(&0x1000u32.to_le_bytes());
        bytes[section+12..section+16].copy_from_slice(&0x1000u32.to_le_bytes());
        bytes[section+36..section+40].copy_from_slice(&0x60000020u32.to_le_bytes());
        for at in [Some(0x1000usize),duplicate.then_some(0x1100usize)].into_iter().flatten() {
            bytes[at..at+3].copy_from_slice(&[0x48,0x8d,0x0d]);
            bytes[at+3..at+7].copy_from_slice(&(0x2000i32-(at as i32+7)).to_le_bytes());
            bytes[at+7..at+13].copy_from_slice(&[0x0f,0x57,0xc9,0x0f,0x28,0xf0]);
        }
        Image::fixture(bytes,vec![true,readable,true])
    }
    #[test]
    fn sensitivity_rip_resolves_slot_instead_of_float() {
        let image=fixture(false,true);
        assert_eq!(rip(&image,"48 8D 0D ?? ?? ?? ?? 0F 57 C9 0F 28 F0",3).unwrap()+8,0x2008);
    }
    #[test]
    fn ambiguous_or_unreadable_signature_is_rejected() {
        let pattern="48 8D 0D ?? ?? ?? ?? 0F 57 C9 0F 28 F0";
        assert!(unique(&fixture(true,true),pattern).is_err());
        assert!(unique(&fixture(false,false),pattern).is_err());
    }
    #[test]
    fn sensitivity_rejects_invalid_samples() {
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -1.0, 101.0] {
            assert!(plausible_sensitivity(value).is_err(), "{value}");
        }
        assert!(plausible_sensitivity(0.001).is_ok());
        assert!(plausible_sensitivity(1.5).is_ok());
        assert!(plausible_sensitivity(100.0).is_ok());
    }
}
