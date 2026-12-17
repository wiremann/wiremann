use wiremann_plugin_api::{
    Plugin, PluginAbiInfo, PluginError, PluginEvent, catch_plugin_panic,
};

struct ExamplePlugin;

impl Plugin for ExamplePlugin {
    fn initialize(&self) -> Result<(), PluginError> {
        catch_plugin_panic("initialization", || {
            eprintln!("[example-plugin] initialized");
            Ok(())
        })?
    }

    fn on_event(&self, event: PluginEvent) -> Result<(), PluginError> {
        catch_plugin_panic("event callback", || match event {
            PluginEvent::TrackChanged { track } => {
                eprintln!("[example-plugin] now playing: {}", track.title);
            }
            PluginEvent::PlaybackStateChanged { state } => {
                eprintln!("[example-plugin] playback state: {state:?}");
            }
            _ => {}
        })
    }

    fn shutdown(&self) -> Result<(), PluginError> {
        Ok(())
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn wiremann_plugin_abi() -> PluginAbiInfo {
    PluginAbiInfo::current()
}

#[unsafe(no_mangle)]
#[allow(improper_ctypes_definitions)]
pub extern "C" fn wiremann_plugin_create() -> Option<&'static dyn Plugin> {
    catch_plugin_panic("plugin construction", || {
        Box::leak(Box::new(ExamplePlugin)) as &'static dyn Plugin
    })
    .ok()
}
