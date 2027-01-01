//! Just enough of WebGL 2 for the film: programs, meshes and their drawing.

use std::collections::HashMap;

use wasm_bindgen::prelude::*;
use web_sys::{
    HtmlCanvasElement, WebGl2RenderingContext as Gl, WebGlBuffer, WebGlContextAttributes,
    WebGlPowerPreference, WebGlProgram, WebGlUniformLocation, WebGlVertexArrayObject,
};

#[derive(Clone, Copy, Debug)]
pub enum Value {
    F(f32),
    V2([f32; 2]),
    V3([f32; 3]),
    V4([f32; 4]),
    M4([f32; 16]),
}

pub type Uniform = (&'static str, Value);

#[derive(Debug)]
pub struct Program {
    program: WebGlProgram,
    places: HashMap<String, WebGlUniformLocation>,
}

#[derive(Debug)]
pub struct Mesh {
    shape: WebGlVertexArrayObject,
    /// Filled again for every frame, by attribute, where asked for.
    buffers: HashMap<&'static str, WebGlBuffer>,
    mode: u32,
    count: i32,
    indexed: bool,
    /// How many times it is drawn, each with its own attributes.
    pub copies: Option<i32>,
}

/// An attribute: its name, how many numbers each point has of it, and the
/// numbers.
pub type Attribute<'a> = (&'static str, i32, &'a [f32]);

/// How a mesh meets what is already drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blend {
    /// It hides what is behind it.
    Solid,
    /// It hides nothing that is drawn later.
    Backdrop,
    /// It is see-through at its edges, and hides what is behind it.
    Edged,
    /// It is see-through.
    Clear,
}

#[derive(Debug)]
pub struct Painter {
    gl: Gl,
}

fn floats(numbers: &[f32]) -> js_sys::Float32Array {
    js_sys::Float32Array::from(numbers)
}

impl Painter {
    pub fn new(canvas: &HtmlCanvasElement) -> Result<Self, JsValue> {
        let wanted = WebGlContextAttributes::new();
        wanted.set_alpha(false);
        wanted.set_antialias(true);
        wanted.set_power_preference(WebGlPowerPreference::HighPerformance);
        let gl: Gl = canvas
            .get_context_with_context_options("webgl2", &wanted)?
            .ok_or("this device draws no WebGL 2")?
            .dyn_into()?;
        gl.enable(Gl::DEPTH_TEST);
        gl.depth_func(Gl::LEQUAL);
        gl.blend_func_separate(
            Gl::SRC_ALPHA,
            Gl::ONE_MINUS_SRC_ALPHA,
            Gl::ONE,
            Gl::ONE_MINUS_SRC_ALPHA,
        );
        Ok(Self { gl })
    }

    /// A program from the parts of its two shaders.
    pub fn program(&self, vertex: &[&str], fragment: &[&str]) -> Result<Program, JsValue> {
        let gl = &self.gl;
        let compile = |kind: u32, head: &str, parts: &[&str]| -> Result<_, JsValue> {
            let shader = gl.create_shader(kind).ok_or("no shader")?;
            let text = format!(
                "#version 300 es\nprecision highp float;\n{head}{}",
                parts.join("\n")
            );
            gl.shader_source(&shader, &text);
            gl.compile_shader(&shader);
            Ok(shader)
        };
        let program = gl.create_program().ok_or("no program")?;
        let shaders = [
            compile(Gl::VERTEX_SHADER, "", vertex)?,
            compile(Gl::FRAGMENT_SHADER, "out vec4 colour;\n", fragment)?,
        ];
        for shader in &shaders {
            gl.attach_shader(&program, shader);
        }
        gl.link_program(&program);
        let linked = gl.get_program_parameter(&program, Gl::LINK_STATUS);
        if !linked.is_truthy() {
            let why = shaders
                .iter()
                .filter_map(|s| gl.get_shader_info_log(s))
                .chain(gl.get_program_info_log(&program))
                .collect::<Vec<_>>();
            return Err(why.join("\n").into());
        }
        for shader in &shaders {
            gl.delete_shader(Some(shader));
        }
        let count = gl
            .get_program_parameter(&program, Gl::ACTIVE_UNIFORMS)
            .as_f64()
            .unwrap_or(0.0) as u32;
        let places = (0..count)
            .filter_map(|i| gl.get_active_uniform(&program, i))
            .filter_map(|u| Some((u.name(), gl.get_uniform_location(&program, &u.name())?)))
            .collect();
        Ok(Program { program, places })
    }

    /// A mesh for `program`. `own` are the attributes of each copy, when it
    /// is drawn many times.
    pub fn mesh(
        &self,
        program: &Program,
        mode: u32,
        attributes: &[Attribute<'_>],
        own: &[Attribute<'_>],
        index: &[u32],
    ) -> Result<Mesh, JsValue> {
        let gl = &self.gl;
        let shape = gl.create_vertex_array().ok_or("no mesh")?;
        gl.bind_vertex_array(Some(&shape));
        let mut buffers = HashMap::new();
        let all = attributes
            .iter()
            .map(|a| (a, 0))
            .chain(own.iter().map(|a| (a, 1)));
        for ((name, size, numbers), each) in all {
            let buffer = gl.create_buffer().ok_or("no buffer")?;
            gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&buffer));
            gl.buffer_data_with_array_buffer_view(
                Gl::ARRAY_BUFFER,
                &floats(numbers),
                Gl::STATIC_DRAW,
            );
            // One the shader has no use for has no place.
            if let Ok(place) = u32::try_from(gl.get_attrib_location(&program.program, name)) {
                gl.enable_vertex_attrib_array(place);
                gl.vertex_attrib_pointer_with_i32(place, *size, Gl::FLOAT, false, 0, 0);
                gl.vertex_attrib_divisor(place, each);
            }
            buffers.insert(*name, buffer);
        }
        if !index.is_empty() {
            let buffer = gl.create_buffer().ok_or("no buffer")?;
            gl.bind_buffer(Gl::ELEMENT_ARRAY_BUFFER, Some(&buffer));
            gl.buffer_data_with_array_buffer_view(
                Gl::ELEMENT_ARRAY_BUFFER,
                &js_sys::Uint32Array::from(index),
                Gl::STATIC_DRAW,
            );
        }
        gl.bind_vertex_array(None);
        let length = |a: &Attribute<'_>| a.2.len() as i32 / a.1;
        Ok(Mesh {
            shape,
            buffers,
            mode,
            count: if index.is_empty() {
                attributes.first().map_or(0, length)
            } else {
                index.len() as i32
            },
            indexed: !index.is_empty(),
            copies: own.first().map(length),
        })
    }

    /// Other numbers for an attribute, as many as it had.
    pub fn refill(&self, mesh: &Mesh, name: &str, numbers: &[f32]) {
        let gl = &self.gl;
        gl.bind_buffer(Gl::ARRAY_BUFFER, mesh.buffers.get(name));
        gl.buffer_sub_data_with_i32_and_array_buffer_view(Gl::ARRAY_BUFFER, 0, &floats(numbers));
    }

    /// Start a picture of this many pixels.
    pub fn clear(&self, width: i32, height: i32) {
        let gl = &self.gl;
        gl.viewport(0, 0, width, height);
        gl.depth_mask(true);
        gl.clear_color(0.0, 0.0, 0.0, 1.0);
        gl.clear(Gl::COLOR_BUFFER_BIT | Gl::DEPTH_BUFFER_BIT);
    }

    /// Set the uniforms `program` has; the others are left.
    pub fn set(&self, program: &Program, uniforms: &[Uniform]) {
        let gl = &self.gl;
        gl.use_program(Some(&program.program));
        for (name, value) in uniforms {
            let Some(place) = program.places.get(*name) else {
                continue;
            };
            let place = Some(place);
            match value {
                Value::F(x) => gl.uniform1f(place, *x),
                Value::V2([x, y]) => gl.uniform2f(place, *x, *y),
                Value::V3([x, y, z]) => gl.uniform3f(place, *x, *y, *z),
                Value::V4([x, y, z, w]) => gl.uniform4f(place, *x, *y, *z, *w),
                Value::M4(m) => gl.uniform_matrix4fv_with_f32_array(place, false, m),
            }
        }
    }

    pub fn draw(&self, program: &Program, mesh: &Mesh, blend: Blend) {
        let gl = &self.gl;
        gl.use_program(Some(&program.program));
        if matches!(blend, Blend::Edged | Blend::Clear) {
            gl.enable(Gl::BLEND);
        } else {
            gl.disable(Gl::BLEND);
        }
        gl.depth_mask(matches!(blend, Blend::Solid | Blend::Edged));
        gl.bind_vertex_array(Some(&mesh.shape));
        match (mesh.indexed, mesh.copies) {
            (true, Some(n)) => {
                gl.draw_elements_instanced_with_i32(mesh.mode, mesh.count, Gl::UNSIGNED_INT, 0, n);
            }
            (true, None) => {
                gl.draw_elements_with_i32(mesh.mode, mesh.count, Gl::UNSIGNED_INT, 0);
            }
            (false, _) => gl.draw_arrays(mesh.mode, 0, mesh.count),
        }
        gl.bind_vertex_array(None);
    }
}

impl Drop for Painter {
    /// A browser keeps only so many of these; the film's goes with it.
    fn drop(&mut self) {
        if let Ok(Some(lose)) = self.gl.get_extension("WEBGL_lose_context") {
            lose.unchecked_into::<web_sys::WebglLoseContext>()
                .lose_context();
        }
    }
}
