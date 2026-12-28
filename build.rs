fn main() {
    embed_resource::compile("ui/zasbar.rc", embed_resource::NONE).manifest_optional().expect("no se pudo incluir el icono");
    let config = slint_build::CompilerConfiguration::new()
        .with_bundled_translations("lang")
        .with_default_translation_context(slint_build::DefaultTranslationContext::None);
    slint_build::compile_with_config("ui/app.slint", config).expect("error en la interfaz Slint");
}
