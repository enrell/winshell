//! OpenCL carregado em tempo de execução (OpenCL.dll do System32, instalada pelo driver de vídeo): sem dependência de
//! compilação, e um PC sem ela só fica sem este motor. `unsafe` porque é chamada direta à biblioteca do driver.

use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

pub type H = *mut c_void;
type E = i32;

unsafe extern "system" {
    fn LoadLibraryExW(nome: *const u16, arquivo: H, opcoes: u32) -> H;
    fn GetProcAddress(modulo: H, nome: *const c_char) -> H;
}

macro_rules! api {
    ($($n:ident($($a:ty),*) -> $r:ty;)*) => {
        #[allow(non_snake_case)]
        struct Api { $($n: unsafe extern "system" fn($($a),*) -> $r,)* }
        impl Api {
            fn carregar() -> Option<Api> {
                let nome: Vec<u16> = "OpenCL.dll\0".encode_utf16().collect();
                // 0x800: só do System32, nunca da pasta do programa
                let m = unsafe { LoadLibraryExW(nome.as_ptr(), null_mut(), 0x800) };
                if m.is_null() { return None; }
                Some(Api { $($n: {
                    let p = unsafe { GetProcAddress(m, concat!(stringify!($n), "\0").as_ptr().cast()) };
                    if p.is_null() { return None; }
                    unsafe { std::mem::transmute::<H, unsafe extern "system" fn($($a),*) -> $r>(p) }
                },)* })
            }
        }
    };
}

api! {
    clGetPlatformIDs(u32, *mut H, *mut u32) -> E;
    clGetPlatformInfo(H, u32, usize, *mut c_void, *mut usize) -> E;
    clGetDeviceIDs(H, u64, u32, *mut H, *mut u32) -> E;
    clGetDeviceInfo(H, u32, usize, *mut c_void, *mut usize) -> E;
    clCreateContext(*const isize, u32, *const H, *const c_void, *mut c_void, *mut E) -> H;
    clReleaseContext(H) -> E;
    clCreateCommandQueueWithProperties(H, H, *const u64, *mut E) -> H;
    clReleaseCommandQueue(H) -> E;
    clCreateProgramWithSource(H, u32, *const *const c_char, *const usize, *mut E) -> H;
    clCreateProgramWithBinary(H, u32, *const H, *const usize, *const *const u8, *mut E, *mut E) -> H;
    clBuildProgram(H, u32, *const H, *const c_char, *const c_void, *mut c_void) -> E;
    clGetProgramBuildInfo(H, H, u32, usize, *mut c_void, *mut usize) -> E;
    clGetProgramInfo(H, u32, usize, *mut c_void, *mut usize) -> E;
    clReleaseProgram(H) -> E;
    clCreateKernel(H, *const c_char, *mut E) -> H;
    clReleaseKernel(H) -> E;
    clGetKernelWorkGroupInfo(H, H, u32, usize, *mut c_void, *mut usize) -> E;
    clSetKernelArg(H, u32, usize, *const c_void) -> E;
    clCreateBuffer(H, u64, usize, *const c_void, *mut E) -> H;
    clCreateSubBuffer(H, u64, u32, *const c_void, *mut E) -> H;
    clEnqueueFillBuffer(H, H, *const c_void, usize, usize, usize, u32, *const H, *mut H) -> E;
    clReleaseMemObject(H) -> E;
    clEnqueueNDRangeKernel(H, H, u32, *const usize, *const usize, *const usize, u32, *const H, *mut H) -> E;
    clEnqueueReadBuffer(H, H, u32, usize, usize, *mut c_void, u32, *const H, *mut H) -> E;
    clEnqueueWriteBuffer(H, H, u32, usize, usize, *const c_void, u32, *const H, *mut H) -> E;
    clGetEventProfilingInfo(H, u32, usize, *mut c_void, *mut usize) -> E;
    clReleaseEvent(H) -> E;
    clFlush(H) -> E;
    clFinish(H) -> E;
}

fn api() -> Option<&'static Api> {
    static A: OnceLock<Option<Api>> = OnceLock::new();
    A.get_or_init(Api::carregar).as_ref()
}

fn ok(e: E, onde: &str) -> Result<(), String> {
    if e == 0 { Ok(()) } else { Err(format!("OpenCL: {onde} falhou ({e})")) }
}

fn texto(f: impl Fn(usize, *mut c_void, *mut usize) -> E) -> String {
    let mut n = 0;
    if f(0, null_mut(), &mut n) != 0 || n == 0 {
        return String::new();
    }
    let mut b = vec![0u8; n];
    f(n, b.as_mut_ptr().cast(), null_mut());
    CStr::from_bytes_until_nul(&b).map(|c| c.to_string_lossy().trim().to_string()).unwrap_or_default()
}

/// Uma placa de vídeo que sabe OpenCL.
#[derive(Clone)]
pub struct Placa {
    id: H,
    pub nome: String,
    pub fabricante: u32,
    pub driver: String,
    pub extensoes: String,
    pub unidades: u32,
}
unsafe impl Send for Placa {}
unsafe impl Sync for Placa {}

pub fn placas() -> Vec<Placa> {
    let Some(a) = api() else { return Vec::new() };
    let mut out = Vec::new();
    unsafe {
        let mut n = 0;
        if (a.clGetPlatformIDs)(0, null_mut(), &mut n) != 0 {
            return out;
        }
        let mut ps = vec![null_mut(); n as usize];
        (a.clGetPlatformIDs)(n, ps.as_mut_ptr(), null_mut());
        for p in ps {
            let mut n = 0;
            if (a.clGetDeviceIDs)(p, 4, 0, null_mut(), &mut n) != 0 {
                continue;
            }
            let mut ds = vec![null_mut(); n as usize];
            (a.clGetDeviceIDs)(p, 4, n, ds.as_mut_ptr(), null_mut());
            for d in ds {
                let t = |q: u32| texto(|n, b, r| (a.clGetDeviceInfo)(d, q, n, b, r));
                let u = |q: u32| {
                    let mut v = 0u32;
                    (a.clGetDeviceInfo)(d, q, 4, (&raw mut v).cast(), null_mut());
                    v
                };
                out.push(Placa { id: d, nome: t(0x102B), fabricante: u(0x1001), driver: t(0x102D), extensoes: t(0x1030), unidades: u(0x1002) });
            }
        }
    }
    out
}

/// Contexto e fila em ordem de uma placa.
pub struct Fila {
    a: &'static Api,
    ctx: H,
    q: H,
    dev: H,
    medir: bool,
    tempos: std::cell::RefCell<Vec<(String, H)>>,
    /// Entra no nome dos kernels no perfil.
    pub rotulo: std::cell::Cell<usize>,
}

pub struct Buf {
    a: &'static Api,
    pub h: H,
    pub bytes: usize,
}
impl Buf {
    /// Um pedaço deste buffer (o começo alinhado em 128 bytes); o OpenCL segura o inteiro enquanto o pedaço existir.
    pub fn parte(&self, ini: usize, bytes: usize) -> Result<Buf, String> {
        assert!(ini % 128 == 0 && ini + bytes <= self.bytes);
        let (mut e, r) = (0, [ini, bytes]);
        let h = unsafe { (self.a.clCreateSubBuffer)(self.h, 1, 0x1220, r.as_ptr().cast(), &mut e) };
        ok(e, "clCreateSubBuffer")?;
        Ok(Buf { a: self.a, h, bytes })
    }
}
impl Drop for Buf {
    fn drop(&mut self) {
        unsafe { (self.a.clReleaseMemObject)(self.h) };
    }
}

pub struct Programa {
    a: &'static Api,
    h: H,
    dev: H,
}
impl Drop for Programa {
    fn drop(&mut self) {
        unsafe { (self.a.clReleaseProgram)(self.h) };
    }
}

pub struct Kernel {
    a: &'static Api,
    h: H,
    dev: H,
    pub nome: String,
}
impl Kernel {
    /// Bytes por linha de execução que não couberam nos registradores.
    pub fn transbordo(&self) -> u64 {
        let mut v = 0u64;
        unsafe { (self.a.clGetKernelWorkGroupInfo)(self.h, self.dev, 0x4109, 8, (&raw mut v).cast(), null_mut()) };
        v
    }
}
impl Drop for Kernel {
    fn drop(&mut self) {
        unsafe { (self.a.clReleaseKernel)(self.h) };
    }
}

#[derive(Clone, Copy)]
pub enum Arg<'a> {
    B(&'a Buf),
    I(i32),
    F(f32),
    /// memória local, em bytes
    L(usize),
}

impl Fila {
    pub fn nova(p: &Placa, medir: bool) -> Result<Fila, String> {
        let a = api().ok_or("OpenCL.dll não encontrada")?;
        unsafe {
            let mut e = 0;
            let ctx = (a.clCreateContext)(null(), 1, &p.id, null(), null_mut(), &mut e);
            ok(e, "clCreateContext")?;
            let props = [0x1093u64, if medir { 2 } else { 0 }, 0];
            let q = (a.clCreateCommandQueueWithProperties)(ctx, p.id, props.as_ptr(), &mut e);
            if e != 0 {
                (a.clReleaseContext)(ctx);
            }
            ok(e, "clCreateCommandQueueWithProperties")?;
            Ok(Fila { a, ctx, q, dev: p.id, medir, tempos: Default::default(), rotulo: Default::default() })
        }
    }

    pub fn buf(&self, bytes: usize) -> Result<Buf, String> {
        let mut e = 0;
        // CL_MEM_READ_WRITE | CL_MEM_ALLOC_HOST_PTR
        let h = unsafe { (self.a.clCreateBuffer)(self.ctx, 1 | 16, bytes.max(64), null(), &mut e) };
        ok(e, "clCreateBuffer")?;
        Ok(Buf { a: self.a, h, bytes: bytes.max(64) })
    }

    pub fn buf_com<T: Copy>(&self, v: &[T]) -> Result<Buf, String> {
        let b = self.buf(size_of_val(v))?;
        self.escrever(&b, v)?;
        Ok(b)
    }

    pub fn escrever<T: Copy>(&self, b: &Buf, v: &[T]) -> Result<(), String> {
        assert!(size_of_val(v) <= b.bytes);
        ok(unsafe { (self.a.clEnqueueWriteBuffer)(self.q, b.h, 1, 0, size_of_val(v), v.as_ptr().cast(), 0, null(), null_mut()) }, "clEnqueueWriteBuffer")
    }

    pub fn zerar(&self, b: &Buf) -> Result<(), String> {
        let z = 0u32;
        ok(unsafe { (self.a.clEnqueueFillBuffer)(self.q, b.h, (&raw const z).cast(), 4, 0, b.bytes / 4 * 4, 0, null(), null_mut()) }, "clEnqueueFillBuffer")
    }

    /// Espera tudo que está na fila e lê o começo de `b`.
    pub fn ler<T: Copy>(&self, b: &Buf, v: &mut [T]) -> Result<(), String> {
        assert!(size_of_val(v) <= b.bytes);
        ok(unsafe { (self.a.clEnqueueReadBuffer)(self.q, b.h, 1, 0, size_of_val(v), v.as_mut_ptr().cast(), 0, null(), null_mut()) }, "clEnqueueReadBuffer")
    }

    pub fn compilar(&self, fonte: &str, opcoes: &str) -> Result<Programa, String> {
        unsafe {
            let mut e = 0;
            let (p, n) = (fonte.as_ptr().cast::<c_char>(), fonte.len());
            let h = (self.a.clCreateProgramWithSource)(self.ctx, 1, &p, &n, &mut e);
            ok(e, "clCreateProgramWithSource")?;
            self.montar(h, opcoes)
        }
    }

    pub fn de_binario(&self, b: &[u8]) -> Result<Programa, String> {
        unsafe {
            let (mut e, mut st) = (0, 0);
            let (p, n) = (b.as_ptr(), b.len());
            let h = (self.a.clCreateProgramWithBinary)(self.ctx, 1, &self.dev, &n, &p, &mut st, &mut e);
            ok(e, "clCreateProgramWithBinary")?;
            self.montar(h, "")
        }
    }

    unsafe fn montar(&self, h: H, opcoes: &str) -> Result<Programa, String> {
        let p = Programa { a: self.a, h, dev: self.dev };
        let o = CString::new(opcoes).unwrap();
        let e = unsafe { (self.a.clBuildProgram)(h, 1, &self.dev, o.as_ptr(), null(), null_mut()) };
        if e != 0 {
            let log = texto(|n, b, r| unsafe { (self.a.clGetProgramBuildInfo)(h, self.dev, 0x1183, n, b, r) });
            return Err(format!("OpenCL: os kernels não compilaram ({e})\n{log}"));
        }
        Ok(p)
    }

    /// Põe na fila; `n` e `wg` com as mesmas dimensões (1 a 3).
    pub fn rodar(&self, k: &Kernel, args: &[Arg], n: &[usize], wg: &[usize]) -> Result<(), String> {
        self.rodar_de(k, args, &[0; 3][..n.len()], n, wg)
    }

    /// `rodar` com os índices globais começando em `de`.
    pub fn rodar_de(&self, k: &Kernel, args: &[Arg], de: &[usize], n: &[usize], wg: &[usize]) -> Result<(), String> {
        assert!(n.len() == wg.len() && n.iter().zip(wg).all(|(n, w)| n % w == 0 && *n > 0), "{}: {n:?} / {wg:?}", k.nome);
        unsafe {
            for (i, a) in args.iter().enumerate() {
                let i = i as u32;
                let e = match a {
                    Arg::B(b) => (self.a.clSetKernelArg)(k.h, i, 8, (&raw const b.h).cast()),
                    Arg::I(v) => (self.a.clSetKernelArg)(k.h, i, 4, (&raw const *v).cast()),
                    Arg::F(v) => (self.a.clSetKernelArg)(k.h, i, 4, (&raw const *v).cast()),
                    Arg::L(n) => (self.a.clSetKernelArg)(k.h, i, *n, null()),
                };
                if e != 0 {
                    return Err(format!("OpenCL: argumento {i} de {} ({e})", k.nome));
                }
            }
            let mut ev = null_mut();
            let pe = if self.medir { &raw mut ev } else { null_mut() };
            let e = (self.a.clEnqueueNDRangeKernel)(self.q, k.h, n.len() as u32, de.as_ptr(), n.as_ptr(), wg.as_ptr(), 0, null(), pe);
            if e != 0 {
                return Err(format!("OpenCL: {} {n:?}/{wg:?} ({e})", k.nome));
            }
            if self.medir {
                self.tempos.borrow_mut().push((format!("{} {}", k.nome, self.rotulo.get()), ev));
            }
        }
        Ok(())
    }

    pub fn enviar(&self) {
        unsafe { (self.a.clFlush)(self.q) };
    }

    pub fn terminar(&self) -> Result<(), String> {
        ok(unsafe { (self.a.clFinish)(self.q) }, "clFinish")
    }

    /// Tempo na placa de cada kernel desde a última vez: (nome, vezes, ms), e o intervalo do primeiro início ao último fim.
    pub fn perfil(&self) -> (Vec<(String, usize, f64)>, f64) {
        let mut m: std::collections::BTreeMap<String, (usize, f64)> = Default::default();
        let (mut ini, mut fim) = (u64::MAX, 0u64);
        for (nome, ev) in self.tempos.borrow_mut().drain(..) {
            let g = |q: u32| {
                let mut v = 0u64;
                unsafe { (self.a.clGetEventProfilingInfo)(ev, q, 8, (&raw mut v).cast(), null_mut()) };
                v
            };
            let (a, b) = (g(0x1282), g(0x1283));
            (ini, fim) = (ini.min(a), fim.max(b));
            let e = m.entry(nome).or_default();
            e.0 += 1;
            e.1 += (b - a) as f64 / 1e6;
            unsafe { (self.a.clReleaseEvent)(ev) };
        }
        let mut v: Vec<_> = m.into_iter().map(|(k, (n, t))| (k, n, t)).collect();
        v.sort_by(|a, b| b.2.total_cmp(&a.2));
        (v, if fim > ini { (fim - ini) as f64 / 1e6 } else { 0.0 })
    }
}
impl Drop for Fila {
    fn drop(&mut self) {
        unsafe {
            (self.a.clFinish)(self.q);
            (self.a.clReleaseCommandQueue)(self.q);
            (self.a.clReleaseContext)(self.ctx);
        }
    }
}

impl Programa {
    pub fn kernel(&self, nome: &str) -> Result<Kernel, String> {
        let mut e = 0;
        let c = CString::new(nome).unwrap();
        let h = unsafe { (self.a.clCreateKernel)(self.h, c.as_ptr(), &mut e) };
        ok(e, nome)?;
        Ok(Kernel { a: self.a, h, dev: self.dev, nome: nome.into() })
    }

    /// O programa já compilado para esta placa e este driver.
    pub fn binario(&self) -> Option<Vec<u8>> {
        unsafe {
            let mut n = 0usize;
            if (self.a.clGetProgramInfo)(self.h, 0x1165, 8, (&raw mut n).cast(), null_mut()) != 0 || n == 0 {
                return None;
            }
            let mut b = vec![0u8; n];
            let p = b.as_mut_ptr();
            ((self.a.clGetProgramInfo)(self.h, 0x1166, 8, (&raw const p).cast_mut().cast(), null_mut()) == 0).then_some(b)
        }
    }

    pub fn aviso(&self) -> String {
        texto(|n, b, r| unsafe { (self.a.clGetProgramBuildInfo)(self.h, self.dev, 0x1183, n, b, r) })
    }
}
