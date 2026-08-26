# Extracted from markdown-editor data/meson.build (desktop, schema, metainfo, icons).

configure_file(
  input: 'io.github.gitmanager.GitManager.desktop.in',
  output: 'io.github.gitmanager.GitManager.desktop',
  configuration: conf,
  install: true,
  install_dir: get_option('datadir') / 'applications',
)

configure_file(
  input: 'io.github.gitmanager.GitManager.metainfo.xml.in',
  output: 'io.github.gitmanager.GitManager.metainfo.xml',
  configuration: conf,
  install: true,
  install_dir: get_option('datadir') / 'metainfo',
)

install_data(
  'io.github.gitmanager.GitManager.gschema.xml',
  install_dir: get_option('datadir') / 'glib-2.0' / 'schemas',
)

glib_compile_schemas = find_program('glib-compile-schemas', required: true)
custom_target(
  'gschemas.compiled',
  input: 'io.github.gitmanager.GitManager.gschema.xml',
  output: 'gschemas.compiled',
  command: [
    glib_compile_schemas,
    meson.current_source_dir(),
    '--targetdir', meson.current_build_dir(),
  ],
  build_by_default: true,
)

install_data(
  'icons/hicolor/scalable/apps' / (application_id + '.svg'),
  install_dir: get_option('datadir') / 'icons' / 'hicolor' / 'scalable' / 'apps',
)

install_data(
  'icons/hicolor/symbolic/apps' / (application_id + '-symbolic.svg'),
  install_dir: get_option('datadir') / 'icons' / 'hicolor' / 'symbolic' / 'apps',
)
