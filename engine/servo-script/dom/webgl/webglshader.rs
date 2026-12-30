/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

// https://www.khronos.org/registry/webgl/specs/latest/1.0/webgl.idl
use std::cell::Cell;
use std::rc::Rc;

use dom_struct::dom_struct;
use js::context::JSContext;
use sanderling_glsl::{Extensions, Limits, Report, Settings, Stage};
use script_bindings::cell::DomRefCell;
use script_bindings::domstring::TracedDOMString;
use script_bindings::reflector::reflect_weak_referenceable_dom_object;
use script_bindings::weakref::WeakRef;
use servo_canvas_traits::webgl::{
    GLLimits, WebGLCommand, WebGLError, WebGLResult, WebGLShaderId, WebGLVersion,
};
#[cfg(feature = "webgl")]
use {
    crate::dom::webgl::extensions::WebGLExtensions,
    crate::dom::webgl::extensions::extfragdepth::EXTFragDepth,
    crate::dom::webgl::extensions::extshadertexturelod::EXTShaderTextureLod,
    crate::dom::webgl::extensions::oesstandardderivatives::OESStandardDerivatives,
    crate::dom::webgl::webglobject::WebGLObject,
    crate::dom::webgl::webglrenderingcontext::{Operation, WebGLRenderingContext},
    crate::dom::webglrenderingcontext::capture_webgl_backtrace,
};

use crate::dom::bindings::codegen::Bindings::WebGLRenderingContextBinding::WebGLRenderingContextConstants as constants;
use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::reflector::DomGlobal;
use crate::dom::bindings::root::DomRoot;
use crate::dom::bindings::str::DOMString;

#[derive(Clone, Copy, Debug, JSTraceable, MallocSizeOf, PartialEq)]
pub(crate) enum ShaderCompilationStatus {
    NotCompiled,
    Succeeded,
    Failed,
}

#[derive(JSTraceable, MallocSizeOf)]
struct DroppableWebGLShader {
    context: WeakRef<WebGLRenderingContext>,
    #[no_trace]
    id: WebGLShaderId,
    marked_for_deletion: Cell<bool>,
}

impl DroppableWebGLShader {
    fn send_with_fallibility(&self, command: WebGLCommand, fallibility: Operation) {
        if let Some(root) = self.context.root() {
            let result = root.sender().send(command, capture_webgl_backtrace());
            if matches!(fallibility, Operation::Infallible) {
                result.expect("Operation failed");
            }
        }
    }

    fn mark_for_deletion(&self, operation_fallibility: Operation) {
        if !self.marked_for_deletion.get() {
            self.marked_for_deletion.set(true);
            self.send_with_fallibility(WebGLCommand::DeleteShader(self.id), operation_fallibility);
        }
    }
}

impl Drop for DroppableWebGLShader {
    fn drop(&mut self) {
        self.mark_for_deletion(Operation::Fallible);
    }
}

#[dom_struct]
pub(crate) struct WebGLShader {
    webgl_object: WebGLObject,
    gl_type: u32,
    source: DomRefCell<TracedDOMString>,
    info_log: DomRefCell<TracedDOMString>,
    attached_counter: Cell<u32>,
    compilation_status: Cell<ShaderCompilationStatus>,
    droppable: DroppableWebGLShader,
}

impl WebGLShader {
    fn new_inherited(context: &WebGLRenderingContext, id: WebGLShaderId, shader_type: u32) -> Self {
        Self {
            webgl_object: WebGLObject::new_inherited(context),
            gl_type: shader_type,
            source: Default::default(),
            info_log: Default::default(),
            attached_counter: Cell::new(0),
            compilation_status: Cell::new(ShaderCompilationStatus::NotCompiled),
            droppable: DroppableWebGLShader {
                context: WeakRef::new(context),
                id,
                marked_for_deletion: Cell::new(false),
            },
        }
    }

    pub(crate) fn maybe_new(
        cx: &mut JSContext,
        context: &WebGLRenderingContext,
        shader_type: u32,
    ) -> Option<DomRoot<Self>> {
        let id = WebGLShaderId::new(context.new_name());
        context.send_command(WebGLCommand::CreateShader(shader_type, id));
        Some(WebGLShader::new(cx, context, id, shader_type))
    }

    pub(crate) fn new(
        cx: &mut JSContext,
        context: &WebGLRenderingContext,
        id: WebGLShaderId,
        shader_type: u32,
    ) -> DomRoot<Self> {
        reflect_weak_referenceable_dom_object(
            cx,
            Rc::new(WebGLShader::new_inherited(context, id, shader_type)),
            &*context.global(),
        )
    }
}

impl WebGLShader {
    pub(crate) fn id(&self) -> WebGLShaderId {
        self.droppable.id
    }

    pub(crate) fn gl_type(&self) -> u32 {
        self.gl_type
    }

    /// glCompileShader
    pub(crate) fn compile(
        &self,
        webgl_version: WebGLVersion,
        limits: &GLLimits,
        ext: &WebGLExtensions,
    ) -> WebGLResult<()> {
        if self.droppable.marked_for_deletion.get() && !self.is_attached() {
            return Err(WebGLError::InvalidValue);
        }
        if self.compilation_status.get() != ShaderCompilationStatus::NotCompiled {
            debug!("Compiling already compiled shader {}", self.id());
        }

        let report = self.translate(webgl_version, limits, ext);
        self.compilation_status.set(match report.text {
            Some(text) => {
                debug!("Shader translated: {}", text);
                self.upcast()
                    .send_command(WebGLCommand::CompileShader(self.id(), text));
                ShaderCompilationStatus::Succeeded
            },
            None => {
                debug!("Shader {} compilation failed: {}", self.id(), report.log);
                ShaderCompilationStatus::Failed
            },
        });

        *self.info_log.borrow_mut() = report.log.into();

        Ok(())
    }

    /// Added for Sanderling, for `WEBGL_debug_shaders`: what the source was made into, or nothing
    /// if it did not compile. It is made again each time instead of being kept, because hardly any
    /// page asks for it.
    pub(crate) fn translated_source(
        &self,
        webgl_version: WebGLVersion,
        limits: &GLLimits,
        ext: &WebGLExtensions,
    ) -> DOMString {
        if !self.successfully_compiled() {
            return DOMString::new();
        }
        let report = self.translate(webgl_version, limits, ext);
        report.text.unwrap_or_default().into()
    }

    fn translate(
        &self,
        webgl_version: WebGLVersion,
        limits: &GLLimits,
        ext: &WebGLExtensions,
    ) -> Report {
        let source = self.source.borrow();

        let webgl2 = webgl_version == WebGLVersion::WebGL2;
        let settings = Settings {
            stage: if self.gl_type == constants::VERTEX_SHADER {
                Stage::Vertex
            } else {
                Stage::Fragment
            },
            webgl2,
            extensions: Extensions {
                derivatives: ext.is_enabled::<OESStandardDerivatives>(),
                texture_lod: ext.is_enabled::<EXTShaderTextureLod>(),
                frag_depth: ext.is_enabled::<EXTFragDepth>(),
            },
            limits: Limits {
                vertex_attributes: limits.max_vertex_attribs,
                vertex_uniform_vectors: limits.max_vertex_uniform_vectors,
                fragment_uniform_vectors: limits.max_fragment_uniform_vectors,
                varying_vectors: limits.max_varying_vectors,
                vertex_output_vectors: limits.max_vertex_output_vectors,
                fragment_input_vectors: limits.max_fragment_input_vectors,
                vertex_textures: limits.max_vertex_texture_image_units,
                fragment_textures: limits.max_texture_image_units,
                combined_textures: limits.max_combined_texture_image_units,
                draw_buffers: if webgl2 { limits.max_draw_buffers } else { 1 },
                least_texel_offset: limits.min_program_texel_offset,
                greatest_texel_offset: limits.max_program_texel_offset as i32,
            },
        };

        sanderling_glsl::check(&source.str(), &settings)
    }

    /// Mark this shader as deleted (if it wasn't previously)
    /// and delete it as if calling glDeleteShader.
    /// Currently does not check if shader is attached
    pub(crate) fn mark_for_deletion(&self, operation_fallibility: Operation) {
        self.droppable.mark_for_deletion(operation_fallibility);
    }

    pub(crate) fn is_marked_for_deletion(&self) -> bool {
        self.droppable.marked_for_deletion.get()
    }

    pub(crate) fn is_deleted(&self) -> bool {
        self.droppable.marked_for_deletion.get() && !self.is_attached()
    }

    pub(crate) fn is_attached(&self) -> bool {
        self.attached_counter.get() > 0
    }

    pub(crate) fn increment_attached_counter(&self) {
        self.attached_counter.set(self.attached_counter.get() + 1);
    }

    pub(crate) fn decrement_attached_counter(&self) {
        assert!(self.attached_counter.get() > 0);
        self.attached_counter.set(self.attached_counter.get() - 1);
    }

    /// glGetShaderInfoLog
    pub(crate) fn info_log(&self) -> DOMString {
        self.info_log.borrow().clone().root()
    }

    /// Get the shader source
    pub(crate) fn source(&self) -> DOMString {
        self.source.borrow().clone().root()
    }

    /// glShaderSource
    pub(crate) fn set_source(&self, source: DOMString) {
        *self.source.borrow_mut() = source.traced();
    }

    pub(crate) fn successfully_compiled(&self) -> bool {
        self.compilation_status.get() == ShaderCompilationStatus::Succeeded
    }
}
