//! Zoom e posição da imagem na área de exibição. Só contas, sem janela nem `unsafe`.
//!
//! Medidas em pixels lógicos, com a origem no meio do palco. `z` é quantos pixels lógicos vale um pixel da imagem;
//! 100% é um pixel da imagem por pixel da tela, ou seja, `z = 1 / escala`.

const RIGIDEZ: f64 = 620.0;
const AMORTECE: f64 = 50.0;
/// Tempo em que a inércia perde dois terços da velocidade.
const FREIO: f64 = 0.10;
/// Quanto da imagem fica à vista quando você a leva para fora.
const PEDACO: f64 = 120.0;
/// A que distância de 100% ou do ajuste o zoom encosta, em logaritmo: uns 3%.
const ENCOSTA: f64 = 0.03;

#[derive(Clone, Copy, Debug)]
pub struct Vista {
    /// Zoom de agora, em animação até `alvo`.
    pub z: f64,
    alvo: f64,
    /// Velocidade do logaritmo do zoom: assim ampliar e reduzir têm o mesmo ritmo.
    vz: f64,
    /// Deslocamento do meio da imagem.
    pub x: f64,
    pub y: f64,
    vx: f64,
    vy: f64,
    ancora: (f64, f64),
    img: (f64, f64),
    palco: (f64, f64),
    escala: f64,
    /// Acompanha o tamanho da janela.
    ajustada: bool,
}

impl Default for Vista {
    fn default() -> Self {
        Vista {
            z: 1.0, alvo: 1.0, vz: 0.0, x: 0.0, y: 0.0, vx: 0.0, vy: 0.0, ancora: (0.0, 0.0),
            img: (1.0, 1.0), palco: (1.0, 1.0), escala: 1.0, ajustada: true,
        }
    }
}

impl Vista {
    /// O maior zoom em que a imagem aparece inteira. Imagem menor que o palco fica em 100%.
    pub fn ajuste(&self) -> f64 {
        (self.palco.0 / self.img.0).min(self.palco.1 / self.img.1).min(1.0 / self.escala).max(1e-6)
    }
    pub fn maximo(&self) -> f64 { (32.0 / self.escala).max(self.ajuste()) }
    pub fn cem(&self) -> f64 { 1.0 / self.escala }
    pub fn no_ajuste(&self) -> bool { self.ajustada }
    /// Zoom para mostrar: 1.0 é 100%.
    pub fn porcento(&self) -> f64 { self.alvo * self.escala }
    pub fn imagem(&self) -> (f64, f64) { self.img }
    pub fn tamanho(&self) -> (f64, f64) { (self.img.0 * self.z, self.img.1 * self.z) }
    /// Com zoom, a imagem vai para onde você quiser, mesmo que um lado dela caiba no palco.
    pub fn arrastavel(&self) -> bool { !self.ajustada }

    /// Outra imagem, já ajustada e sem animação.
    pub fn nova(&mut self, img: (f64, f64)) {
        self.img = (img.0.max(1.0), img.1.max(1.0));
        self.ajustar();
        self.pular();
    }
    /// A mesma foto mudou de medida (giro ou corte): continua ajustada, com movimento.
    pub fn mudar_imagem(&mut self, img: (f64, f64)) {
        self.img = (img.0.max(1.0), img.1.max(1.0));
        self.ajustar();
    }
    /// Informa o tamanho do palco e a escala da tela. Chame a cada quadro.
    pub fn por_palco(&mut self, palco: (f64, f64), escala: f64) {
        let novo = (palco.0.max(1.0), palco.1.max(1.0));
        if novo == self.palco && escala == self.escala { return; }
        let parada = self.z == self.alvo;
        self.palco = novo;
        self.escala = escala.max(0.1);
        if self.ajustada {
            self.alvo = self.ajuste();
            if parada { self.pular(); }
        } else {
            self.alvo = self.alvo.clamp(self.ajuste(), self.maximo());
        }
        self.prender();
    }

    pub fn ajustar(&mut self) {
        self.alvo = self.ajuste();
        self.ajustada = true;
        self.ancora = (0.0, 0.0);
        (self.vx, self.vy) = (0.0, 0.0);
    }
    /// Multiplica o zoom mantendo parado o ponto da imagem que está em `p`.
    pub fn zoom(&mut self, fator: f64, p: (f64, f64)) {
        let antes = self.alvo;
        // Os passos miúdos do touchpad só encostam em um marco ao passar por ele: se encostassem sempre, nunca sairiam de lá.
        self.levar(antes * fator, p, |marco, novo| fator.ln().abs() >= ENCOSTA || (antes - marco) * (novo - marco) < 0.0);
    }
    pub fn ir_para(&mut self, z: f64, p: (f64, f64)) { self.levar(z, p, |_, _| true); }
    fn levar(&mut self, z: f64, p: (f64, f64), vale: impl Fn(f64, f64) -> bool) {
        let minimo = self.ajuste();
        // Perto de 100% e do ajuste, encosta neles: a roda anda em passos que raramente cairiam no número exato.
        let mut novo = z.clamp(minimo, self.maximo());
        for marco in [self.cem(), minimo] { if (novo / marco).ln().abs() < ENCOSTA && vale(marco, novo) { novo = marco; } }
        self.alvo = novo;
        self.ajustada = novo <= minimo;
        self.ancora = p;
        (self.vx, self.vy) = (0.0, 0.0);
    }
    /// Posição na régua de zoom, de 0 (ajuste) a 1 (máximo), em escala logarítmica.
    pub fn regua(&self) -> f64 {
        let (a, b) = (self.ajuste().ln(), self.maximo().ln());
        if b - a < 1e-6 { 0.0 } else { ((self.alvo.ln() - a) / (b - a)).clamp(0.0, 1.0) }
    }
    pub fn da_regua(&mut self, t: f64) {
        let (a, b) = (self.ajuste().ln(), self.maximo().ln());
        self.ir_para((a + (b - a) * t.clamp(0.0, 1.0)).exp(), (0.0, 0.0));
    }

    pub fn por_posicao(&mut self, x: f64, y: f64) {
        (self.x, self.y) = (x, y);
        (self.vx, self.vy) = (0.0, 0.0);
        self.prender();
    }
    /// Solta depois de arrastar, com a velocidade em pixels por segundo.
    pub fn lancar(&mut self, vx: f64, vy: f64) {
        let teto = 4000.0;
        (self.vx, self.vy) = (vx.clamp(-teto, teto), vy.clamp(-teto, teto));
    }
    /// Vai direto para o fim da animação.
    pub fn pular(&mut self) {
        self.por_zoom(self.alvo);
        if self.ajustada { (self.x, self.y) = (0.0, 0.0); }
        (self.vz, self.vx, self.vy) = (0.0, 0.0, 0.0);
        self.prender();
    }

    fn por_zoom(&mut self, z: f64) {
        let k = z / self.z;
        self.x = self.ancora.0 - (self.ancora.0 - self.x) * k;
        self.y = self.ancora.1 - (self.ancora.1 - self.y) * k;
        self.z = z;
    }
    fn prender(&mut self) {
        let sobra = |img: f64, palco: f64| { let l = img * self.z; (l + palco) / 2.0 - PEDACO.min(l).min(palco) };
        let (lx, ly) = (sobra(self.img.0, self.palco.0), sobra(self.img.1, self.palco.1));
        let (x, y) = (self.x.clamp(-lx, lx), self.y.clamp(-ly, ly));
        if x != self.x { self.vx = 0.0; }
        if y != self.y { self.vy = 0.0; }
        (self.x, self.y) = (x, y);
    }

    /// Avança a animação. Devolve se ainda há movimento.
    pub fn passo(&mut self, dt: f64, movimento: bool) -> bool {
        if !movimento {
            self.pular();
            return false;
        }
        let mut resta = dt.clamp(0.0, 0.1);
        while resta > 0.0 {
            let h = resta.min(1.0 / 480.0);
            resta -= h;
            if self.z != self.alvo {
                let falta = (self.alvo / self.z).ln();
                self.vz += (RIGIDEZ * falta - AMORTECE * self.vz) * h;
                if falta.abs() < 2e-4 && self.vz.abs() < 0.02 {
                    self.por_zoom(self.alvo);
                    self.vz = 0.0;
                } else {
                    self.por_zoom(self.z * (self.vz * h).exp());
                }
            }
            if self.vx != 0.0 || self.vy != 0.0 {
                self.x += self.vx * h;
                self.y += self.vy * h;
                let k = (-h / FREIO).exp();
                (self.vx, self.vy) = (self.vx * k, self.vy * k);
                if self.vx.hypot(self.vy) < 12.0 { (self.vx, self.vy) = (0.0, 0.0); }
            }
            // De volta ao ajuste, ela retorna ao meio.
            if self.ajustada && (self.x != 0.0 || self.y != 0.0) {
                let k = (-h / 0.07).exp();
                (self.x, self.y) = (self.x * k, self.y * k);
                if self.x.hypot(self.y) < 0.3 && self.z == self.alvo { (self.x, self.y) = (0.0, 0.0); }
            }
            self.prender();
        }
        self.ajustada && (self.x != 0.0 || self.y != 0.0) || self.z != self.alvo || self.vx != 0.0 || self.vy != 0.0
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    fn vista(img: (f64, f64), palco: (f64, f64), e: f64) -> Vista {
        let mut v = Vista::default();
        v.por_palco(palco, e);
        v.nova(img);
        v
    }
    fn assentar(v: &mut Vista) { for _ in 0..600 { if !v.passo(1.0 / 60.0, true) { return; } } panic!("nunca parou"); }

    #[test]
    fn ajuste_cabe_e_nao_aumenta_imagem_pequena() {
        let v = vista((6000.0, 4000.0), (1280.0, 800.0), 1.0);
        assert!((v.z - 0.2).abs() < 1e-9);
        assert_eq!(v.tamanho(), (1200.0, 800.0));
        assert!(!v.arrastavel());
        // Em pé, quem manda é a altura.
        assert!((vista((1000.0, 4000.0), (1280.0, 800.0), 1.0).z - 0.2).abs() < 1e-9);
        // Ícone: 100%, contado em pixels da tela.
        assert_eq!(vista((32.0, 32.0), (1280.0, 800.0), 1.5).porcento(), 1.0);
    }
    #[test]
    fn zoom_mantem_o_ponto_do_mouse_no_meio_do_caminho_tambem() {
        let mut v = vista((6000.0, 4000.0), (1280.0, 800.0), 1.0);
        v.ir_para(1.0, (0.0, 0.0));
        assentar(&mut v);
        let p = (200.0, -120.0);
        let u = ((p.0 - v.x) / v.z, (p.1 - v.y) / v.z);
        v.zoom(2.0, p);
        let mut quadros = 0;
        loop {
            let anda = v.passo(1.0 / 60.0, true);
            let n = ((p.0 - v.x) / v.z, (p.1 - v.y) / v.z);
            assert!((n.0 - u.0).abs() < 1e-6 && (n.1 - u.1).abs() < 1e-6, "{n:?} {u:?}");
            quadros += 1;
            if !anda { break; }
        }
        assert!(quadros > 3 && quadros < 40, "{quadros}");
        assert_eq!(v.z, 2.0);
    }
    #[test]
    fn anda_livre_deixa_um_pedaco_e_volta_ao_meio() {
        let mut v = vista((6000.0, 4000.0), (1280.0, 800.0), 1.0);
        v.ir_para(0.5, (600.0, 300.0));
        assentar(&mut v);
        v.por_posicao(99999.0, -99999.0);
        assert_eq!((v.x, v.y), ((3000.0 + 1280.0) / 2.0 - 120.0, -((2000.0 + 800.0) / 2.0 - 120.0)));
        // Em pé e mais estreita que o palco: também anda para o lado.
        let mut p = vista((1000.0, 4000.0), (1280.0, 800.0), 1.0);
        p.ir_para(0.4, (0.0, 0.0));
        assentar(&mut p);
        p.por_posicao(300.0, 0.0);
        assert!(p.arrastavel());
        assert_eq!(p.x, 300.0);
        v.ajustar();
        assentar(&mut v);
        assert_eq!((v.x, v.y), (0.0, 0.0));
        assert!(v.no_ajuste());
    }
    #[test]
    fn janela_muda_e_o_ajuste_acompanha() {
        let mut v = vista((6000.0, 4000.0), (1280.0, 800.0), 1.0);
        v.por_palco((640.0, 800.0), 1.0);
        assert!((v.z - 640.0 / 6000.0).abs() < 1e-9);
        v.ir_para(1.0, (0.0, 0.0));
        assentar(&mut v);
        v.por_palco((900.0, 700.0), 1.0);
        assert_eq!(v.z, 1.0);
    }
    #[test]
    fn encosta_em_cem_por_cento_e_respeita_limites() {
        let mut v = vista((6000.0, 4000.0), (1280.0, 800.0), 1.5);
        v.ir_para(1.01 / 1.5, (0.0, 0.0));
        assert!((v.porcento() - 1.0).abs() < 1e-9);
        v.zoom(1e9, (0.0, 0.0));
        assert!((v.porcento() - 32.0).abs() < 1e-9);
        v.zoom(1e-9, (0.0, 0.0));
        assert!(v.no_ajuste());
        v.da_regua(1.0);
        assert!((v.regua() - 1.0).abs() < 1e-9);
        v.da_regua(0.5);
        assert!((v.regua() - 0.5).abs() < 0.02);
    }
    #[test]
    fn devagar_sai_do_ajuste_e_passa_por_cem_por_cento() {
        let mut v = vista((6000.0, 4000.0), (1280.0, 800.0), 1.5);
        let comeco = v.ajuste();
        for n in 1..=50 { v.zoom(1.01, (0.0, 0.0)); assert!((v.alvo / comeco - 1.01f64.powi(n)).abs() < 1e-9, "parou no passo {n}"); }
        // Ao passar por 100%, para nele uma vez, e segue.
        let mut cem = 0;
        for _ in 0..400 { let antes = v.alvo; v.zoom(1.01, (0.0, 0.0)); assert!(v.alvo > antes); cem += (v.alvo == v.cem()) as u32; }
        assert_eq!(cem, 1);
        for _ in 0..400 { v.zoom(1.0 / 1.01, (0.0, 0.0)); cem += (v.alvo == v.cem()) as u32; }
        assert_eq!((cem, v.no_ajuste()), (2, false));
        for _ in 0..99 { v.zoom(1.0 / 1.01, (0.0, 0.0)); }
        assert!(v.no_ajuste());
    }
    #[test]
    fn inercia_curta_e_para_na_borda() {
        let mut v = vista((6000.0, 4000.0), (1280.0, 800.0), 1.0);
        v.ir_para(1.0, (0.0, 0.0));
        assentar(&mut v);
        v.lancar(1000.0, 0.0);
        let mut t = 0;
        while v.passo(1.0 / 60.0, true) { t += 1; assert!(t < 60); }
        assert!(v.x > 60.0 && v.x < 130.0, "{}", v.x);
        v.lancar(1e9, 0.0);
        for _ in 0..200 { v.passo(1.0 / 60.0, true); }
        assert!(v.x <= 3520.0);
        // Sem movimento, tudo pula para o fim.
        v.zoom(2.0, (0.0, 0.0));
        assert!(!v.passo(0.01, false));
        assert_eq!(v.z, 2.0);
    }
}
