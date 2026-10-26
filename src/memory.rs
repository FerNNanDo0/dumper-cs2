//! Fronteira Win32: somente consulta e leitura, handles liberados por RAII.
//! Nenhuma API de escrita remota, elevacao de privilegios ou carregamento de plugins.
use std::{ffi::c_void, mem::size_of};

type Handle = *mut c_void;
#[repr(C)]
struct ProcessEntry {
    size: u32,
    usage: u32,
    pid: u32,
    heap: usize,
    module: u32,
    threads: u32,
    parent: u32,
    priority: i32,
    flags: u32,
    exe: [u16; 260],
}
#[repr(C)]
struct ModuleEntry {
    size: u32,
    id: u32,
    pid: u32,
    global_usage: u32,
    usage: u32,
    base: *mut u8,
    bytes: u32,
    module: Handle,
    name: [u16; 256],
    path: [u16; 260],
}
#[repr(C)]
struct MemoryInfo {
    base: *mut c_void,
    allocation: *mut c_void,
    allocation_protect: u32,
    partition: u16,
    region_size: usize,
    state: u32,
    protect: u32,
    kind: u32,
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> Handle;
    fn Process32FirstW(h: Handle, p: *mut ProcessEntry) -> i32;
    fn Process32NextW(h: Handle, p: *mut ProcessEntry) -> i32;
    fn Module32FirstW(h: Handle, p: *mut ModuleEntry) -> i32;
    fn Module32NextW(h: Handle, p: *mut ModuleEntry) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    fn ReadProcessMemory(
        h: Handle,
        address: *const c_void,
        out: *mut c_void,
        len: usize,
        read: *mut usize,
    ) -> i32;
    fn VirtualQueryEx(h: Handle, address: *const c_void, out: *mut MemoryInfo, len: usize)
    -> usize;
    fn CloseHandle(h: Handle) -> i32;
    fn GetExitCodeProcess(h: Handle, code: *mut u32) -> i32;
}
struct Owned(Handle);
impl Drop for Owned {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
fn snapshot(flags: u32, pid: u32) -> Result<Owned, String> {
    let h = unsafe { CreateToolhelp32Snapshot(flags, pid) };
    if h.is_null() || h as isize == -1 {
        Err(format!("Snapshot: {}", std::io::Error::last_os_error()))
    } else {
        Ok(Owned(h))
    }
}
fn wide(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|&x| x == 0).unwrap_or(s.len())])
}
#[derive(Clone)]
pub struct Module {
    pub name: String,
    pub base: usize,
    pub size: usize,
}
pub struct Process {
    handle: Owned,
    pub pid: u32,
}
impl Process {
    /// Rejeita nomes duplicados: nunca escolhe arbitrariamente entre dois processos.
    pub fn open() -> Result<Self, String> {
        let snap = snapshot(2, 0)?;
        let mut e: ProcessEntry = unsafe { std::mem::zeroed() };
        e.size = size_of::<ProcessEntry>() as u32;
        let mut ok = unsafe { Process32FirstW(snap.0, &mut e) };
        let mut ids = Vec::new();
        while ok != 0 {
            if wide(&e.exe).eq_ignore_ascii_case("cs2.exe") {
                ids.push(e.pid);
            }
            ok = unsafe { Process32NextW(snap.0, &mut e) };
        }
        if ids.len() != 1 {
            return Err(format!(
                "Esperado um cs2.exe aberto; encontrados {}.",
                ids.len()
            ));
        }
        // PROCESS_VM_READ | PROCESS_QUERY_INFORMATION. Sem WRITE/VM_OPERATION.
        let h = unsafe { OpenProcess(0x0010 | 0x0400, 0, ids[0]) };
        if h.is_null() {
            return Err(format!(
                "Acesso de leitura negado: {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(Self {
            handle: Owned(h),
            pid: ids[0],
        })
    }
    pub fn alive(&self) -> bool {
        let mut code = 0;
        unsafe { GetExitCodeProcess(self.handle.0, &mut code) != 0 && code == 259 }
    }
    pub fn modules(&self) -> Result<Vec<Module>, String> {
        let snap = snapshot(0x8 | 0x10, self.pid)?;
        let mut e: ModuleEntry = unsafe { std::mem::zeroed() };
        e.size = size_of::<ModuleEntry>() as u32;
        let mut ok = unsafe { Module32FirstW(snap.0, &mut e) };
        let mut out = Vec::new();
        while ok != 0 {
            out.push(Module {
                name: wide(&e.name),
                base: e.base as usize,
                size: e.bytes as usize,
            });
            ok = unsafe { Module32NextW(snap.0, &mut e) };
        }
        if out.is_empty() {
            Err("Nao foi possivel listar modulos.".into())
        } else {
            Ok(out)
        }
    }
    /// Leitura exata limitada: dados parciais nunca sao tratados como resultado valido.
    pub fn read(&self, address: usize, length: usize) -> Option<Vec<u8>> {
        if !(0x10000..0x0000_8000_0000_0000).contains(&address)
            || length == 0
            || length > 256 * 1024 * 1024
            || address.checked_add(length)? >= 0x0000_8000_0000_0000
        {
            return None;
        }
        let mut out = vec![0; length];
        let mut count = 0;
        let ok = unsafe {
            ReadProcessMemory(
                self.handle.0,
                address as _,
                out.as_mut_ptr() as _,
                length,
                &mut count,
            )
        };
        (ok != 0 && count == length).then_some(out)
    }
    pub fn u32(&self, a: usize) -> Option<u32> {
        Some(u32::from_le_bytes(self.read(a, 4)?.try_into().ok()?))
    }

    /// Strings sao limitadas, inclusive quando o alvo nao fornece terminador.
    pub fn string(&self, a: usize) -> Option<String> {
        let mut out = Vec::new();
        for i in 0..128 {
            let b = *self.read(a.checked_add(i)?, 1)?.first()?;
            if b == 0 {
                return String::from_utf8(out).ok();
            }
            if !b.is_ascii() || b.is_ascii_control() {
                return None;
            }
            out.push(b);
        }
        None
    }
    /// Consulta regioes somente dentro da imagem indicada. Nao percorre memoria pessoal de outros processos.
    pub fn image(&self, m: &Module) -> Result<Image, String> {
        if m.size < 4096 || m.size > 256 * 1024 * 1024 {
            return Err("Tamanho de modulo fora do limite.".into());
        }
        let end = m.base.checked_add(m.size).ok_or("Overflow no modulo")?;
        let mut image = Image {
            module: m.clone(),
            data: vec![0; m.size],
            valid: vec![false; (m.size + 4095) / 4096],
        };
        let mut a = m.base;
        while a < end {
            let mut info: MemoryInfo = unsafe { std::mem::zeroed() };
            let got = unsafe {
                VirtualQueryEx(self.handle.0, a as _, &mut info, size_of::<MemoryInfo>())
            };
            if got != size_of::<MemoryInfo>() {
                return Err("VirtualQueryEx falhou.".into());
            }
            let next = (info.base as usize)
                .checked_add(info.region_size)
                .ok_or("Overflow de regiao")?
                .min(end);
            if next <= a {
                return Err("Regiao sem progresso.".into());
            }
            if info.state == 0x1000
                && info.protect & 0x100 == 0
                && matches!(info.protect & 0xff, 2 | 4 | 8 | 0x20 | 0x40 | 0x80)
            {
                while a < next {
                    let len = (next - a).min(4096);
                    if let Some(bytes) = self.read(a, len) {
                        let off = a - m.base;
                        image.data[off..off + len].copy_from_slice(&bytes);
                        if len == 4096 {
                            image.valid[off / 4096] = true;
                        }
                    }
                    a += len;
                }
            }
            a = next;
        }
        Ok(image)
    }
}
pub struct Image {
    pub module: Module,
    pub data: Vec<u8>,
    valid: Vec<bool>,
}
impl Image {
    #[cfg(test)]
    pub fn fixture(data: Vec<u8>, valid: Vec<bool>) -> Self {
        Self { module: Module { name: "client.dll".into(), base: 0x180000000, size: data.len() }, data, valid }
    }

    pub fn slice(&self, off: usize, n: usize) -> Option<&[u8]> {
        let end = off.checked_add(n)?;
        if n == 0
            || end > self.data.len()
            || !(off / 4096..=(end - 1) / 4096).all(|i| self.valid[i])
        {
            return None;
        }
        self.data.get(off..end)
    }
    pub fn u16(&self, o: usize) -> Option<u16> {
        Some(u16::from_le_bytes(self.slice(o, 2)?.try_into().ok()?))
    }
    pub fn u32(&self, o: usize) -> Option<u32> {
        Some(u32::from_le_bytes(self.slice(o, 4)?.try_into().ok()?))
    }
    pub fn ptr(&self, o: usize) -> Option<usize> {
        Some(u64::from_le_bytes(self.slice(o, 8)?.try_into().ok()?) as usize)
    }
    /// Examina apenas secoes executaveis de um PE x64 validado.
    pub fn code_ranges(&self) -> Result<Vec<(usize, usize)>, String> {
        if self.slice(0, 2) != Some(b"MZ") {
            return Err("Modulo sem MZ".into());
        }
        let pe = self.u32(0x3c).ok_or("Cabecalho ilegivel")? as usize;
        if self.slice(pe, 4) != Some(b"PE\0\0") || self.u16(pe + 4) != Some(0x8664) {
            return Err("PE nao e x64".into());
        }
        let count = self.u16(pe + 6).ok_or("Secoes ausentes")? as usize;
        if count > 96 {
            return Err("Secoes acima do limite".into());
        }
        let table = pe + 24 + self.u16(pe + 20).ok_or("Optional header ausente")? as usize;
        let mut ranges = Vec::new();
        for i in 0..count {
            let h = table + i * 40;
            let rva = self.u32(h + 12).ok_or("Secao ilegivel")? as usize;
            let size = self.u32(h + 8).ok_or("Secao ilegivel")? as usize;
            let flags = self.u32(h + 36).ok_or("Secao ilegivel")?;
            if flags & 0x20000000 != 0
                && rva
                    .checked_add(size)
                    .is_some_and(|end| end <= self.data.len())
            {
                ranges.push((rva, size))
            }
        }
        Ok(ranges)
    }
}
