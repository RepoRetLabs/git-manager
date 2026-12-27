# Desktop, schema, metainfo, icons, man page.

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

# Source files live under icons/Adwaita/. The desktop shell looks up the
# application icon in hicolor. In-app names use the git-manager theme, which
# inherits Adwaita for anything this package does not ship.
install_data(
  'icons/git-manager/index.theme',
  install_dir: get_option('datadir') / 'icons' / 'git-manager',
)

install_data(
  'icons/Adwaita/app' / (application_id + '.svg'),
  install_dir: get_option('datadir') / 'icons' / 'hicolor' / 'scalable' / 'apps',
)

install_data(
  'icons/Adwaita/app' / (application_id + '-symbolic.svg'),
  'icons/Adwaita/app' / (application_id + '-busy-symbolic.svg'),
  install_dir: get_option('datadir') / 'icons' / 'hicolor' / 'symbolic' / 'apps',
)

install_data(
  'icons/Adwaita/app' / (application_id + '.svg'),
  'icons/Adwaita/settings/preferences-desktop-display-symbolic.svg',
  'icons/Adwaita/settings/web-browser-symbolic.svg',
  install_dir: get_option('datadir') / 'icons' / 'git-manager' / 'scalable' / 'apps',
)

install_data(
  'icons/Adwaita/app' / (application_id + '-symbolic.svg'),
  'icons/Adwaita/app' / (application_id + '-busy-symbolic.svg'),
  install_dir: get_option('datadir') / 'icons' / 'git-manager' / 'symbolic' / 'apps',
)

install_data(
  'icons/Adwaita/settings/applications-system-symbolic.svg',
  install_dir: get_option('datadir') / 'icons' / 'git-manager' / 'scalable' / 'categories',
)

install_data(
  'icons/Adwaita/folder/folder-documents-symbolic.svg',
  'icons/Adwaita/folder/folder-publicshare-symbolic.svg',
  'icons/Adwaita/folder/folder-symbolic.svg',
  'icons/Adwaita/folder/user-trash-symbolic.svg',
  install_dir: get_option('datadir') / 'icons' / 'git-manager' / 'scalable' / 'places',
)

install_data(
  'icons/Adwaita/python/text-x-python.svg',
  install_dir: get_option('datadir') / 'icons' / 'git-manager' / 'scalable' / 'mimetypes',
)

install_data(
  'icons/Adwaita/alert/dialog-information-symbolic.svg',
  'icons/Adwaita/alert/dialog-warning-symbolic.svg',
  'icons/Adwaita/alert/info-outline-symbolic.svg',
  'icons/Adwaita/folder/folder-open-symbolic.svg',
  'icons/Adwaita/folder/folder-visiting-symbolic.svg',
  'icons/Adwaita/archive/software-update-available-symbolic.svg',
  install_dir: get_option('datadir') / 'icons' / 'git-manager' / 'scalable' / 'status',
)

install_data(
  'icons/Adwaita/ai/ai-generated-symbolic.svg',
  'icons/Adwaita/ai/ai-symbolic.svg',
  'icons/Adwaita/list/checkbox-symbolic.svg',
  'icons/Adwaita/view/delta-symbolic.svg',
  'icons/Adwaita/document/document-edit-symbolic.svg',
  'icons/Adwaita/document/document-new-symbolic.svg',
  'icons/Adwaita/document/document-open-recent-symbolic.svg',
  'icons/Adwaita/document/document-open-symbolic.svg',
  'icons/Adwaita/document/document-print-symbolic.svg',
  'icons/Adwaita/document/document-revert-rtl-symbolic.svg',
  'icons/Adwaita/document/document-revert-symbolic.svg',
  'icons/Adwaita/document/document-save-symbolic.svg',
  'icons/Adwaita/archive/document-send-symbolic.svg',
  'icons/Adwaita/edit/edit-clear-all-symbolic.svg',
  'icons/Adwaita/edit/edit-copy-symbolic.svg',
  'icons/Adwaita/edit/edit-select-symbolic.svg',
  'icons/Adwaita/emoji/emoji-people-symbolic.svg',
  'icons/Adwaita/chrome/focus-legacy-systray-symbolic.svg',
  'icons/Adwaita/folder/folder-new-symbolic.svg',
  'icons/Adwaita/list/format-indent-less-symbolic.svg',
  'icons/Adwaita/list/format-indent-more-symbolic.svg',
  'icons/Adwaita/text/format-text-bold-symbolic.svg',
  'icons/Adwaita/object/format-text-codeblock-symbolic.svg',
  'icons/Adwaita/object/format-text-inlinecode-symbolic.svg',
  'icons/Adwaita/text/format-text-group-symbolic.svg',
  'icons/Adwaita/text/format-text-italic-symbolic.svg',
  'icons/Adwaita/text/format-text-normal-symbolic.svg',
  'icons/Adwaita/text/format-text-strikethrough-symbolic.svg',
  'icons/Adwaita/text/format-text-underline-symbolic.svg',
  'icons/Adwaita/github/github-symbolic.svg',
  'icons/Adwaita/github/github.svg',
  'icons/Adwaita/navigation/go-down-symbolic.svg',
  'icons/Adwaita/navigation/go-next-symbolic.svg',
  'icons/Adwaita/navigation/go-up-symbolic.svg',
  'icons/Adwaita/library/help-about-symbolic.svg',
  'icons/Adwaita/image/insert-image-symbolic.svg',
  'icons/Adwaita/link/insert-link-symbolic.svg',
  'icons/Adwaita/object/insert-object-symbolic.svg',
  'icons/Adwaita/text/insert-text-symbolic.svg',
  'icons/Adwaita/archive/io.github.gitmanager.archive-close-symbolic.svg',
  # object/lang-function-symbolic.svg stays in the catalog and is not
  # installed. Debian libgtksourceview-5-common owns that hicolor path.
  'icons/Adwaita/list/list-add-symbolic.svg',
  'icons/Adwaita/chrome/list-drag-handle-symbolic.svg',
  'icons/Adwaita/list/list-remove-symbolic.svg',
  'icons/Adwaita/library/mail-mark-junk-symbolic.svg',
  'icons/Adwaita/github/mail-reply-sender-symbolic.svg',
  'icons/Adwaita/chrome/media-record-symbolic.svg',
  'icons/Adwaita/object/object-select-symbolic.svg',
  'icons/Adwaita/chrome/open-menu-symbolic.svg',
  'icons/Adwaita/archive/package-x-generic-symbolic.svg',
  'icons/Adwaita/navigation/pan-down-symbolic.svg',
  'icons/Adwaita/navigation/pan-end-symbolic.svg',
  'icons/Adwaita/view/ruler-right-symbolic.svg',
  'icons/Adwaita/library/selection-mode-symbolic.svg',
  'icons/Adwaita/chrome/system-search-symbolic.svg',
  'icons/Adwaita/settings/system-diagnostics-symbolic.svg',
  'icons/Adwaita/sidebar/sidebar-show-right-symbolic.svg',
  'icons/Adwaita/sidebar/sidebar-show-symbolic.svg',
  'icons/Adwaita/chrome/tab-new-symbolic.svg',
  'icons/Adwaita/spell/tools-check-spelling-symbolic.svg',
  'icons/Adwaita/object/utilities-terminal-symbolic.svg',
  'icons/Adwaita/branch/vcs-branch-arrow-symbolic.svg',
  'icons/Adwaita/branch/vcs-branch-compare-arrows-symbolic.svg',
  'icons/Adwaita/branch/vcs-branch-compare-symbolic.svg',
  'icons/Adwaita/branch/vcs-branch-delete-symbolic.svg',
  'icons/Adwaita/branch/vcs-branch-fork-symbolic.svg',
  'icons/Adwaita/branch/vcs-branch-merged-symbolic.svg',
  'icons/Adwaita/branch/vcs-branch-symbolic.svg',
  'icons/Adwaita/branch/vcs-git-symbolic.svg',
  'icons/Adwaita/branch/vcs-merge-symbolic.svg',
  'icons/Adwaita/view/view-dual-symbolic.svg',
  'icons/Adwaita/object/view-grid-symbolic.svg',
  'icons/Adwaita/object/view-horizontal-line-symbolic.svg',
  'icons/Adwaita/list/view-list-bullet-round-symbolic.svg',
  'icons/Adwaita/list/view-list-bullet-symbolic.svg',
  'icons/Adwaita/list/view-list-checklist-symbolic.svg',
  'icons/Adwaita/list/view-list-group-symbolic.svg',
  'icons/Adwaita/list/view-list-ordered-symbolic.svg',
  'icons/Adwaita/list/view-list-symbolic.svg',
  'icons/Adwaita/list/view-list-theme-symbolic.svg',
  'icons/Adwaita/view/view-more-symbolic.svg',
  'icons/Adwaita/view/padlock-closed-symbolic.svg',
  'icons/Adwaita/view/view-pin-symbolic.svg',
  'icons/Adwaita/view/view-paged-symbolic.svg',
  'icons/Adwaita/view/view-restore-symbolic.svg',
  'icons/Adwaita/view/view-reveal-symbolic.svg',
  'icons/Adwaita/chrome/window-close-symbolic.svg',
  'icons/Adwaita/chrome/window-maximize-symbolic.svg',
  'icons/Adwaita/chrome/window-restore-symbolic.svg',
  install_dir: get_option('datadir') / 'icons' / 'git-manager' / 'scalable' / 'actions',
)

install_man('git-mgr.1')
