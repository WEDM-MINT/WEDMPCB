//! Rysowanie OpenGL (glow): grupy trojkatow i linii z kolorem w wierzcholku, cieniowanie jak w WEDMCAD.
//! Kazde rysowanie moze miec wlasne przesuniecie (czesc przeciagana mysza), krycie i zabarwienie (zaznaczenie).
use crate::scena::{Grupa, Wierz};
use eframe::glow::{self, HasContext};

const VS: &str = r#"#version 330 core
layout(location=0) in vec3 aPos;
layout(location=1) in vec3 aNrm;
layout(location=2) in vec4 aCol;
uniform mat4 uVP;
uniform mat3 uRot;
uniform vec3 uOff;
uniform vec3 uPrzes;
out vec4 vCol;
out vec3 vN;
void main(){
    gl_Position = uVP * vec4(aPos + uPrzes + uOff, 1.0);
    vCol = aCol;
    vN = uRot * aNrm;
}
"#;
const FS: &str = r#"#version 330 core
in vec4 vCol;
in vec3 vN;
uniform float uSwiatlo;
uniform float uAlfa;
uniform vec4 uBarwa;
out vec4 oCol;
void main(){
    float s = 1.0;
    if (uSwiatlo > 0.5) {
        float d = abs(dot(normalize(vN), normalize(vec3(0.35, 0.5, 0.8))));
        s = 0.35 + 0.65 * d;
    }
    vec3 c = mix(vCol.rgb * s, uBarwa.rgb, uBarwa.a);
    oCol = vec4(c, vCol.a * uAlfa);
}
"#;

pub struct Bufor { vao: glow::VertexArray, vbo: glow::Buffer, pub n: i32, linie: bool }

pub struct Gpu { prog: glow::Program }

/// Parametry jednego rysowania.
#[derive(Clone, Copy)]
pub struct Styl { pub alfa: f32, pub barwa: [f32; 4], pub przes: [f32; 3], pub swiatlo: bool, pub glebia: bool, pub zapis_glebi: bool }
impl Default for Styl {
    fn default() -> Self { Styl { alfa: 1.0, barwa: [0.0; 4], przes: [0.0; 3], swiatlo: true, glebia: true, zapis_glebi: true } }
}

fn bajty(v: &[Wierz]) -> &[u8] { unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v)) } }

impl Gpu {
    pub fn nowy(gl: &glow::Context) -> Result<Gpu, String> {
        unsafe {
            let prog = gl.create_program()?;
            let mut sh = vec![];
            for (typ, src) in [(glow::VERTEX_SHADER, VS), (glow::FRAGMENT_SHADER, FS)] {
                let s = gl.create_shader(typ)?;
                gl.shader_source(s, src);
                gl.compile_shader(s);
                if !gl.get_shader_compile_status(s) { return Err(gl.get_shader_info_log(s)); }
                gl.attach_shader(prog, s);
                sh.push(s);
            }
            gl.link_program(prog);
            if !gl.get_program_link_status(prog) { return Err(gl.get_program_info_log(prog)); }
            for s in sh { gl.detach_shader(prog, s); gl.delete_shader(s); }
            Ok(Gpu { prog })
        }
    }

    pub fn wgraj(&self, gl: &glow::Context, g: &Grupa) -> Option<Bufor> {
        if g.wierz.is_empty() { return None; }
        unsafe {
            let vao = gl.create_vertex_array().ok()?;
            let vbo = gl.create_buffer().ok()?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bajty(&g.wierz), glow::STATIC_DRAW);
            let krok = std::mem::size_of::<Wierz>() as i32;
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, krok, 0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, krok, 12);
            gl.enable_vertex_attrib_array(2);
            gl.vertex_attrib_pointer_f32(2, 4, glow::UNSIGNED_BYTE, true, krok, 24);
            gl.bind_vertex_array(None);
            Some(Bufor { vao, vbo, n: g.wierz.len() as i32, linie: g.linie })
        }
    }

    pub fn usun(&self, gl: &glow::Context, b: Bufor) {
        unsafe { gl.delete_vertex_array(b.vao); gl.delete_buffer(b.vbo); }
    }

    /// Ustawia kamere i stan GL na poczatek klatki.
    pub fn poczatek(&self, gl: &glow::Context, vp: &[f32; 16], rot: &[f32; 9], oko: [f64; 3]) {
        unsafe {
            gl.use_program(Some(self.prog));
            gl.uniform_matrix_4_f32_slice(gl.get_uniform_location(self.prog, "uVP").as_ref(), false, vp);
            gl.uniform_matrix_3_f32_slice(gl.get_uniform_location(self.prog, "uRot").as_ref(), false, rot);
            gl.uniform_3_f32(gl.get_uniform_location(self.prog, "uOff").as_ref(), -oko[0] as f32, -oko[1] as f32, -oko[2] as f32);
            gl.enable(glow::BLEND);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            gl.disable(glow::CULL_FACE);
            gl.clear(glow::DEPTH_BUFFER_BIT);
        }
    }

    /// Rysuje caly bufor albo jego zakres (pierwszy, liczba).
    pub fn rysuj(&self, gl: &glow::Context, b: &Bufor, zakres: Option<(i32, i32)>, s: Styl) {
        unsafe {
            let u = |n: &str| gl.get_uniform_location(self.prog, n);
            gl.uniform_1_f32(u("uAlfa").as_ref(), s.alfa);
            gl.uniform_1_f32(u("uSwiatlo").as_ref(), if s.swiatlo && !b.linie { 1.0 } else { 0.0 });
            gl.uniform_4_f32(u("uBarwa").as_ref(), s.barwa[0], s.barwa[1], s.barwa[2], s.barwa[3]);
            gl.uniform_3_f32(u("uPrzes").as_ref(), s.przes[0], s.przes[1], s.przes[2]);
            if s.glebia { gl.enable(glow::DEPTH_TEST); gl.depth_func(glow::LEQUAL); } else { gl.disable(glow::DEPTH_TEST); }
            gl.depth_mask(s.zapis_glebi);
            gl.bind_vertex_array(Some(b.vao));
            let (od, ile) = zakres.unwrap_or((0, b.n));
            if b.linie { gl.line_width(1.5); }
            gl.draw_arrays(if b.linie { glow::LINES } else { glow::TRIANGLES }, od, ile);
            gl.bind_vertex_array(None);
            gl.depth_mask(true);
        }
    }
}
