/// Runtime context passed to every translator method.
///
/// Provides tenant scoping and the source system label so translators
/// don't need to carry this state themselves.
pub struct TranslatorContext {
    pub tenant_id: String,
    pub source_system: String,
}
