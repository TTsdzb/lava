//! Shared metadata for shortcuts, menus and the command palette.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CommandDescriptor {
    pub id: CommandId,
    pub label: &'static str,
    pub keywords: &'static [&'static str],
    pub group: &'static str,
    pub default_shortcut: Option<&'static str>,
    pub desktop_only: bool,
    pub requires_editor: bool,
    pub shortcut_key: Option<&'static str>,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct CommandRegistry;

// Keep the enum, stable wire IDs and descriptors in one table.
macro_rules! commands {
    ($($variant:ident, $id:literal, $label:literal, $group:literal, $shortcut:expr, $key:expr, $desktop:literal, $editor:literal, $zh:literal, $en:literal;)+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum CommandId { $($variant,)+ }

        impl CommandId {
            pub const fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $id,)+ }
            }
        }

        const COMMANDS: &[CommandDescriptor] = &[
            $(CommandDescriptor {
                id: CommandId::$variant, label: $label, keywords: &[$id, $group, $zh, $en], group: $group,
                default_shortcut: $shortcut, shortcut_key: $key,
                desktop_only: $desktop, requires_editor: $editor,
            },)+
        ];
    };
}

commands! {
    VaultOpen, "vault.open", "打开知识库", "知识库", None, None, false, false, "打开文件夹", "open folder vault";
    NoteNew, "note.new", "新建笔记", "笔记", Some("mod+n"), None, false, false, "创建文档", "create new note";
    NoteSave, "note.save", "保存笔记", "笔记", Some("mod+s"), None, false, true, "写入文件", "save file";
    SwitcherOpen, "switcher.open", "快速切换", "导航", Some("mod+p"), Some("quickSwitcher"), false, false, "跳转笔记标题", "quick switcher go to heading";
    PaletteOpen, "palette.open", "命令面板", "导航", Some("f1"), Some("commandPalette"), false, false, "执行命令", "command palette";
    SearchGlobal, "search.global", "全库搜索", "搜索", Some("mod+shift+f"), Some("globalSearch"), false, false, "全文查找", "global search";
    SearchFind, "search.find", "页内查找", "搜索", Some("mod+f"), None, false, true, "搜索当前笔记", "find in note";
    SearchReplace, "search.replace", "查找和替换", "搜索", Some("mod+h"), None, false, true, "替换文本", "find replace";
    ToggleMode, "view.toggle_mode", "切换阅读与编辑", "视图", Some("mod+e"), Some("toggleMode"), false, true, "源码预览", "edit read mode";
    ToggleSplit, "view.toggle_split", "切换分屏", "视图", Some("mod+\\"), Some("toggleSplit"), true, true, "左右双栏", "split preview";
    ToggleSidebar, "view.toggle_sidebar", "切换侧边栏", "视图", Some("mod+b"), None, false, false, "目录文件树", "toggle sidebar";
    ToggleBacklinks, "view.toggle_backlinks", "切换反向链接", "视图", Some("mod+shift+b"), None, false, true, "引用关系", "toggle backlinks";
    SettingsOpen, "settings.open", "设置", "视图", Some("mod+,"), None, false, false, "偏好选项", "preferences settings";
    TabClose, "tab.close", "关闭标签页", "导航", Some("mod+w"), None, true, true, "关闭页面", "close tab";
    TabNext, "tab.next", "下一个标签页", "导航", Some("mod+tab"), None, true, true, "切换页面", "next tab";
    HistoryBack, "history.back", "后退", "导航", Some("alt+left"), None, false, false, "历史返回", "history back";
    HistoryForward, "history.forward", "前进", "导航", Some("alt+right"), None, false, false, "历史前进", "history forward";
    FormatDocument, "format.document", "格式化当前文档", "格式化", Some("shift+alt+f"), Some("formatDocument"), false, true, "排版全文", "format document";
    FormatDprintOnly, "format.dprint_only", "仅规范化 Markdown 结构", "格式化", None, None, false, true, "整理结构", "normalize markdown";
    FormatCjkSpacing, "format.cjk_spacing", "中英文与数字自动加空格", "格式化", Some("mod+alt+s"), None, false, true, "中英间距", "cjk spacing space";
    FormatTable, "format.table", "格式化 Markdown 表格", "格式化", None, None, false, true, "对齐列", "align table";
    FormatCjkPunctuation, "format.cjk_punctuation", "修正中文全角/半角标点", "格式化", None, None, false, true, "中文标点", "cjk punctuation";
    FrontmatterTouchLastUpdate, "frontmatter.touch_last_update", "更新 Frontmatter 修改时间 (last-update)", "笔记", None, None, false, true, "修改日期", "frontmatter timestamp last update";
    MediaInsert, "media.insert", "插入媒体文件", "媒体与同步", None, None, false, true, "附件图片音视频", "insert media";
    MediaScanAssetsTmp, "media.scan_assets_tmp", "立即扫描并压缩临时媒体 (assets-tmp)", "媒体与同步", None, None, true, false, "压缩图片", "compress temporary assets";
    MediaScanOrphans, "media.scan_orphans", "扫描孤立附件", "媒体与同步", None, None, false, false, "清理附件", "unused orphan media";
    ToggleFormatOnSave, "format.toggle_on_save", "切换「保存时自动格式化」", "格式化", None, None, false, false, "自动排版", "format on save";
    CycleTextWrap, "format.cycle_text_wrap", "切换「段落换行策略」", "格式化", None, None, false, false, "自动折行", "text wrap";
    ToggleAppearance, "view.toggle_appearance", "切换深浅外观", "视图", None, None, false, false, "深色浅色主题", "theme light dark";
    ShortcutsOpen, "shortcuts.open", "自定义快捷键", "设置", None, None, false, false, "按键绑定", "keyboard shortcuts keybindings";
}

impl CommandRegistry {
    pub fn all(&self) -> &'static [CommandDescriptor] {
        COMMANDS
    }

    pub fn get(&self, id: &str) -> Option<&'static CommandDescriptor> {
        COMMANDS.iter().find(|c| c.id.as_str() == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn unique_ids_and_shortcuts() {
        let mut ids = HashSet::new();
        let mut keys = HashSet::new();
        for command in CommandRegistry.all() {
            assert!(ids.insert(command.id.as_str()));
            if let Some(key) = command.default_shortcut {
                assert!(keys.insert(key), "{key}");
            }
        }
    }

    #[test]
    fn distinct_search_and_format_bindings() {
        for (id, key) in [
            ("format.document", "shift+alt+f"),
            ("search.global", "mod+shift+f"),
            ("switcher.open", "mod+p"),
            ("palette.open", "f1"),
        ] {
            assert_eq!(
                CommandRegistry.get(id).and_then(|cmd| cmd.default_shortcut),
                Some(key)
            );
        }
        assert!(
            CommandRegistry
                .get("media.scan_assets_tmp")
                .is_some_and(|cmd| cmd.desktop_only)
        );
    }
}

mod ranking;
pub use ranking::{NoteMatch, rank_commands, rank_notes};
