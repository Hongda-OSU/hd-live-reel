import { useEffect, useEffectEvent, useRef, useState } from "react";
import { CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu } from "@tauri-apps/api/menu";
import type { Reel } from "../api";
import { reelLabel } from "../project";

export type MenuCommand =
  "new" | "add" | "export" | "keep" | "reset" | "factory" | "remove" | "first" | "last" | "sidebar";

const COMMANDS: [MenuCommand, string, string][] = [
  ["new", "新建片子", "CmdOrCtrl+N"],
  ["add", "添加照片…", "CmdOrCtrl+O"],
  ["export", "导出…", "CmdOrCtrl+E"],
  // Rarely wanted, so here rather than on every settings page.
  ["keep", "存为我的默认设置…", ""],
  ["reset", "恢复为我的默认设置…", ""],
  ["factory", "恢复出厂设置…", ""],
  ["remove", "删除这个片子…", "CmdOrCtrl+Shift+Backspace"],
  // No shortcut: ⌥← and ⌥→ already move a clip, and a menu shortcut
  // would also fire while typing a caption.
  ["first", "移到最前", ""],
  ["last", "移到最后", ""],
  ["sidebar", "隐藏片段栏", "Ctrl+CmdOrCtrl+S"],
];

/** Puts up the menu bar, in Chinese like the rest of the app; its 文件,
 * 显示 and 片段 menus run `onCommand`, and 文件 › 打开最近的片子 lists
 * `reels` for `onOpenReel`. `enabled` greys out commands that can't run
 * now (`open` the whole list), since the menu bar stays usable while a
 * dialog covers the window. */
export function useAppMenu(
  enabled: Record<MenuCommand | "open", boolean>,
  /** Names the 显示 menu's item for what it will do. */
  sidebarOpen: boolean,
  reels: Reel[],
  onCommand: (command: MenuCommand) => void,
  onOpenReel: (id: string) => void,
) {
  const run = useEffectEvent(onCommand);
  const openReel = useEffectEvent(onOpenReel);
  const [items, setItems] = useState<Map<MenuCommand, MenuItem> | null>(null);
  const [recent, setRecent] = useState<Submenu | null>(null);
  const rebuilding = useRef(Promise.resolve());

  useEffect(() => {
    void (async () => {
      const commands = new Map<MenuCommand, MenuItem>();
      for (const [id, text, accelerator] of COMMANDS) {
        commands.set(
          id,
          await MenuItem.new({
            id,
            text,
            accelerator: accelerator || undefined,
            enabled: false,
            action: () => run(id),
          }),
        );
      }
      const separator = () => PredefinedMenuItem.new({ item: "Separator" });
      const reelsMenu = await Submenu.new({ text: "打开最近的片子", enabled: false, items: [] });
      const window = await Submenu.new({
        text: "窗口",
        items: [
          await PredefinedMenuItem.new({ item: "Minimize", text: "最小化" }),
          await PredefinedMenuItem.new({ item: "Maximize", text: "缩放" }),
          await PredefinedMenuItem.new({ item: "Fullscreen", text: "进入全屏幕" }),
          await separator(),
          await PredefinedMenuItem.new({ item: "BringAllToFront", text: "前置全部窗口" }),
        ],
      });
      const menu = await Menu.new({
        items: [
          // macOS names the first menu after the app, whatever its text.
          await Submenu.new({
            text: "HD Live Reel",
            items: [
              await PredefinedMenuItem.new({ item: { About: null }, text: "关于 HD Live Reel" }),
              await separator(),
              await PredefinedMenuItem.new({ item: "Services", text: "服务" }),
              await separator(),
              await PredefinedMenuItem.new({ item: "Hide", text: "隐藏 HD Live Reel" }),
              await PredefinedMenuItem.new({ item: "HideOthers", text: "隐藏其他" }),
              await PredefinedMenuItem.new({ item: "ShowAll", text: "全部显示" }),
              await separator(),
              await PredefinedMenuItem.new({ item: "Quit", text: "退出 HD Live Reel" }),
            ],
          }),
          await Submenu.new({
            text: "文件",
            items: [
              commands.get("new")!,
              reelsMenu,
              await separator(),
              commands.get("add")!,
              commands.get("export")!,
              await separator(),
              commands.get("keep")!,
              commands.get("reset")!,
              commands.get("factory")!,
              await separator(),
              commands.get("remove")!,
              await separator(),
              await PredefinedMenuItem.new({ item: "CloseWindow", text: "关闭窗口" }),
            ],
          }),
          // Text fields need these for ⌘C, ⌘V and the like to work.
          await Submenu.new({
            text: "编辑",
            items: [
              await PredefinedMenuItem.new({ item: "Undo", text: "撤销" }),
              await PredefinedMenuItem.new({ item: "Redo", text: "重做" }),
              await separator(),
              await PredefinedMenuItem.new({ item: "Cut", text: "剪切" }),
              await PredefinedMenuItem.new({ item: "Copy", text: "拷贝" }),
              await PredefinedMenuItem.new({ item: "Paste", text: "粘贴" }),
              await PredefinedMenuItem.new({ item: "SelectAll", text: "全选" }),
            ],
          }),
          await Submenu.new({ text: "显示", items: [commands.get("sidebar")!] }),
          await Submenu.new({
            text: "片段",
            items: [commands.get("first")!, commands.get("last")!],
          }),
          window,
        ],
      });
      await menu.setAsAppMenu();
      await window.setAsWindowsMenuForNSApp();
      setItems(commands);
      setRecent(reelsMenu);
    })();
  }, []);

  const { new: fresh, add, export: exporting, keep, reset, factory, remove, first, last, sidebar, open } = enabled;
  useEffect(() => {
    if (!items) return;
    const now: Record<MenuCommand, boolean> = {
      new: fresh,
      add,
      export: exporting,
      keep,
      reset,
      factory,
      remove,
      first,
      last,
      sidebar,
    };
    for (const [id, item] of items) void item.setEnabled(now[id]);
  }, [items, fresh, add, exporting, keep, reset, factory, remove, first, last, sidebar]);

  useEffect(() => {
    void recent?.setEnabled(open);
  }, [recent, open]);

  // Rebuilt whenever a project is made, opened, renamed or deleted.
  const labels = JSON.stringify(reels.map((reel) => [reel.id, reelLabel(reel), reel.current]));
  useEffect(() => {
    if (!recent) return;
    // One rebuild at a time, so two quick ones can't interleave.
    rebuilding.current = rebuilding.current.then(async () => {
      for (const old of await recent.items()) await recent.remove(old);
      const entries = await Promise.all(
        (JSON.parse(labels) as [string, string, boolean][]).map(async ([id, text, current]) => {
          // macOS flips the tick on click; it moves only once the project
          // has opened and the list is rebuilt.
          const item: CheckMenuItem = await CheckMenuItem.new({
            id: `reel-${id}`,
            text,
            checked: current,
            action: () => {
              void item.setChecked(current);
              if (!current) openReel(id);
            },
          });
          return item;
        }),
      );
      await recent.append(entries);
    });
  }, [recent, labels]);

  useEffect(() => {
    void items?.get("sidebar")!.setText(sidebarOpen ? "隐藏片段栏" : "显示片段栏");
  }, [items, sidebarOpen]);
}
