use super::*;

/// Resolver: specifier → project-relative module name.
pub(super) struct ProjectResolver {
    project: Arc<CompiledProject>,
}

impl ProjectResolver {
    pub(super) fn new(project: Arc<CompiledProject>) -> Self {
        Self { project }
    }
}

impl Resolver for ProjectResolver {
    fn resolve<'js>(
        &mut self,
        _ctx: &Ctx<'js>,
        base: &str,
        name: &str,
        _attributes: Option<ImportAttributes<'js>>,
    ) -> rquickjs::Result<String> {
        // The same rule the compile-time gate applies, enforced again here so a
        // hand-built module table cannot smuggle a bare import past the AST scan
        // (`HBOT_BARE_IMPORT`).
        modules::resolve_module(base, name, |candidate| self.project.contains(candidate))
            .map_err(|error| rquickjs::Error::new_resolving_message(base, name, error.to_string()))
    }
}

/// Loader: module name → declared QuickJS module.
pub(super) struct ProjectLoader {
    project: Arc<CompiledProject>,
}

impl ProjectLoader {
    pub(super) fn new(project: Arc<CompiledProject>) -> Self {
        Self { project }
    }
}

impl Loader for ProjectLoader {
    fn load<'js>(
        &mut self,
        ctx: &Ctx<'js>,
        name: &str,
        _attributes: Option<ImportAttributes<'js>>,
    ) -> rquickjs::Result<Module<'js, Declared>> {
        if name == modules::HOST_MODULE_ID {
            return Module::declare(ctx.clone(), name.to_owned(), host_api::HOST_MODULE_SOURCE);
        }

        let source = self
            .project
            .module(name)
            .map(|module| module.js.clone())
            .ok_or_else(|| {
                rquickjs::Error::new_loading_message(
                    name.to_owned(),
                    format!("module `{name}` is not in the compiled project"),
                )
            })?;

        Module::declare(ctx.clone(), name.to_owned(), source)
    }
}
