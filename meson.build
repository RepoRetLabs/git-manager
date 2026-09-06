# Extracted from markdown-editor meson.build (Meson + Cargo wrapper).
# Rename project(), application_id, and the custom_target with the new app.

project(
  'git-manager',
  version: '0.1.0',
  meson_version: '>= 1.3.0',
  license: 'GPL-3.0-or-later',
  default_options: [
    'warning_level=2',
    'buildtype=debugoptimized',
  ],
)

gnome = import('gnome')

application_id = 'io.github.gitmanager.GitManager'

# Probe toolkit .pc files. Cargo links gtk4, libadwaita, libgit2,
# gtksourceview-5, vte-2.91-gtk4, libsoup-3.0, and libsecret-1;
# Meson does not compile Rust itself.
dependency('gtk4', version: '>= 4.18')
dependency('libadwaita-1', version: '>= 1.7')
dependency('vte-2.91-gtk4')
dependency('libgit2')
dependency('gtksourceview-5', version: '>= 5.16')
dependency('libsoup-3.0')
dependency('libsecret-1')

conf = configuration_data()
conf.set('app_id', application_id)
conf.set('binary', 'git-mgr')
conf.set('version', meson.project_version())

subdir('data')

cargo = find_program('cargo', required: true)
cargo_wrapper = find_program('build-aux/cargo.sh', required: true)

custom_target(
  'git-mgr',
  output: 'git-mgr',
  console: true,
  build_always_stale: true,
  build_by_default: true,
  install: true,
  install_dir: get_option('bindir'),
  command: [
    cargo_wrapper,
    meson.project_build_root(),
    meson.project_source_root(),
    '@OUTPUT@',
    get_option('buildtype'),
    cargo,
  ],
)

# Uninstalled `meson devenv -C build ./git-mgr` (or build-aux/run-dev.sh).
devenv = environment()
devenv.prepend('XDG_DATA_DIRS', meson.project_source_root() / 'data')
devenv.set('GSETTINGS_SCHEMA_DIR', meson.project_build_root() / 'data')
meson.add_devenv(devenv)

# Do not call gnome.post_install here: a user PKG_CONFIG_SYSROOT_DIR
# rewrites gio-2.0.pc paths and breaks meson compile. Installed schema,
# desktop, and icon caches are dpkg triggers (glib via GTK,
# hicolor-icon-theme in packaging Depends).
