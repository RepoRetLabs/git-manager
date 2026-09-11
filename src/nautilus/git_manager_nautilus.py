"""GNOME Files menu to open a Git worktree in Git Manager.

Core Git Manager does not Depend on Nautilus. This extension shows
Open in Git Manager when the selection is a worktree, a ``.git`` directory,
or a gitdir file. It never executes gitdir contents; ``git-mgr`` resolves.
"""

# GObject Introspection attributes are not known to pylint at analysis time.
# pylint: disable=no-member

from __future__ import annotations

import os
from collections.abc import Callable
from typing import Any

import gi

gi.require_version("Gio", "2.0")
gi.require_version("GObject", "2.0")
gi.require_version("Nautilus", "4.0")

from gi.repository import Gio, GObject, Nautilus  # pylint: disable=wrong-import-position

APP_DESKTOP_ID = "io.github.gitmanager.GitManager.desktop"
MENU_NAME = "GitManagerNautilus::open"


def is_git_open_target(path: str) -> bool:
    """Return True if *path* is a worktree, git directory, or gitdir file."""
    if not path:
        return False
    if os.path.isdir(path):
        if os.path.exists(os.path.join(path, ".git")):
            return True
        head = os.path.join(path, "HEAD")
        objects = os.path.join(path, "objects")
        commondir = os.path.join(path, "commondir")
        return os.path.isfile(head) and (
            os.path.isdir(objects) or os.path.isfile(commondir)
        )
    base = os.path.basename(path)
    return os.path.isfile(path) and base in (".git", "gitdir")


def file_path(file_info: Any) -> str | None:
    """Local filesystem path for a Nautilus file, or None."""
    if file_info is None:
        return None
    if file_info.get_uri_scheme() != "file":
        return None
    location = file_info.get_location()
    if location is None:
        return None
    path = location.get_path()
    if not path:
        return None
    return path


def launch_git_manager(path: str) -> None:
    """Launch Git Manager on *path* (worktree or gitdir)."""
    files = [Gio.File.new_for_path(path)]
    info = Gio.DesktopAppInfo.new(APP_DESKTOP_ID)
    if info is not None:
        info.launch(files, None)
        return
    app = Gio.AppInfo.create_from_commandline(
        "git-mgr",
        "Git Manager",
        Gio.AppInfoCreateFlags.NONE,
    )
    if app is not None:
        app.launch(files, None)


def menu_item_for(path: str, activate: Callable[..., Any]) -> Nautilus.MenuItem:
    """Build the Open in Git Manager item for *path*."""
    item = Nautilus.MenuItem(
        name=MENU_NAME,
        label="Open in Git Manager",
        tip="Open this Git worktree in Git Manager",
        icon="io.github.gitmanager.GitManager",
    )
    item.connect("activate", activate, path)
    return item


class GitManagerMenuProvider(GObject.GObject, Nautilus.MenuProvider):
    """Nautilus menu provider for Git Manager."""

    def get_file_items(self, *args: Any) -> list[Nautilus.MenuItem] | None:
        """Items for the selected files (Nautilus 3 and 4 signatures)."""
        files = args[-1]
        if not files or len(files) != 1:
            return None
        path = file_path(files[0])
        if path is None or not is_git_open_target(path):
            return None
        return [menu_item_for(path, self._on_activate)]

    def get_background_items(self, *args: Any) -> list[Nautilus.MenuItem] | None:
        """Items for empty space in a folder."""
        folder = args[-1]
        path = file_path(folder)
        if path is None or not is_git_open_target(path):
            return None
        return [menu_item_for(path, self._on_activate)]

    def _on_activate(self, item: Any, path: str) -> None:
        """Open the captured path in Git Manager."""
        del item
        launch_git_manager(path)
