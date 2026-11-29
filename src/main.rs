use nih_plug::prelude::*;
use stereo_expander::ExpanderPlugin;

fn main() {
    nih_export_standalone::<ExpanderPlugin>();
}
