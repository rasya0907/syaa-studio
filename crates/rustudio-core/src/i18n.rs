//! Syaa Studio UI language table for the main surfaces Syaa Studio controls
//! (start page, Settings appearance section, theme picker, common dialogs).
//! Upstream has no i18n system, so this is a small static table keyed by a
//! stable string id; unknown keys/languages fall back to English, then the
//! key itself. Roblox technical terms (Explorer, Properties, Workspace, ...)
//! are intentionally not translated.

/// Languages offered in Settings > Appearance > Bahasa (Language).
pub const LANGUAGES: &[(&str, &str)] = &[
    ("id", "Bahasa Indonesia"),
    ("en", "English"),
    ("ja", "日本語"),
    ("ms", "Bahasa Melayu"),
    ("es", "Español"),
    ("zh", "中文"),
    ("ko", "한국어"),
];

/// Active UI language id (`RUSTUDIO_UI_LANGUAGE` > saved > `"id"`).
pub fn language_id() -> &'static str {
    crate::rustudio_settings::performance_value("ui_language")
}

/// Translate `key` into the active UI language.
pub fn tr(key: &'static str) -> &'static str {
    tr_in(language_id(), key)
}

/// Translate `key` into `lang` (falls back to English, then the key).
pub fn tr_in(lang: &str, key: &'static str) -> &'static str {
    let row = match STRINGS.iter().find(|(k, _)| *k == key) {
        Some((_, row)) => *row,
        None => return key,
    };
    // Row order matches LANGUAGES: id, en, ja, ms, es, zh, ko.
    let idx = match lang {
        "id" => 0,
        "ja" => 2,
        "ms" => 3,
        "es" => 4,
        "zh" => 5,
        "ko" => 6,
        _ => 1,
    };
    row.get(idx).copied().filter(|s| !s.is_empty()).unwrap_or(row[1])
}

const STRINGS: &[(&str, [&str; 7])] = &[
    ("new_place", ["Place Baru", "New Place", "新規プレイス", "Place Baharu", "Nuevo lugar", "新建场景", "새 플레이스"]),
    ("file", ["File", "File", "ファイル", "Fail", "Archivo", "文件", "파일"]),
    ("folder", ["Folder", "Folder", "フォルダ", "Folder", "Carpeta", "文件夹", "폴더"]),
    ("recent", ["Terbaru", "Recent", "最近", "Terkini", "Recientes", "最近", "최근"]),
    ("devices", ["Perangkat", "Devices", "デバイス", "Peranti", "Dispositivos", "设备", "기기"]),
    ("templates", ["Template", "Templates", "テンプレート", "Templat", "Plantillas", "模板", "템플릿"]),
    ("mine", ["Milikku", "Mine", "マイプレイス", "Saya", "Míos", "我的", "내 것"]),
    ("shared", ["Dibagikan", "Shared", "共有", "Dikongsi", "Compartidos", "共享", "공유됨"]),
    ("files", ["File", "Files", "ファイル", "Fail", "Archivos", "文件", "파일"]),
    ("search_hint", ["Cari template, place, file…", "Search templates, places, files…", "テンプレート・プレイス・ファイルを検索…", "Cari templat, place, fail…", "Buscar plantillas, lugares, archivos…", "搜索模板、场景、文件…", "템플릿, 플레이스, 파일 검색…"]),
    ("sign_in", ["Masuk", "Sign in", "サインイン", "Log masuk", "Iniciar sesión", "登录", "로그인"]),
    ("no_recent", ["Belum ada place terbaru", "No recent places yet", "最近のプレイスはまだありません", "Tiada place terkini lagi", "Aún no hay lugares recientes", "暂无最近场景", "최근 플레이스가 없습니다"]),
    ("browse_templates", ["Lihat Template", "Browse Templates", "テンプレートを見る", "Lihat Templat", "Ver plantillas", "浏览模板", "템플릿 보기"]),
    ("choose_theme", ["Pilih tema — tap langsung ganti & tersimpan:", "Pick a theme — tap to apply & save:", "テーマを選ぶ — タップですぐ適用・保存:", "Pilih tema — ketik untuk guna & simpan:", "Elige un tema — toca para aplicar y guardar:", "选择主题 — 点按立即应用并保存:", "테마 선택 — 탭하면 바로 적용·저장:"]),
    ("customize_theme", ["Sesuaikan Tema…", "Customize Theme…", "テーマをカスタマイズ…", "Sesuaikan Tema…", "Personalizar tema…", "自定义主题…", "테마 사용자 지정…"]),
    ("manage_addons", ["Kelola Addon…", "Manage Addons…", "アドオンを管理…", "Urus Addon…", "Gestionar complementos…", "管理插件…", "애드온 관리…"]),
    ("tweak_colors", ["Ubah warna langsung, atau jelajahi addon tema", "Tweak colors live, or browse and manage theme addons", "色をライブで調整、またはテーマアドオンを管理", "Ubah warna secara langsung, atau urus addon tema", "Ajusta colores en vivo o gestiona complementos de temas", "实时调整颜色，或浏览管理主题插件", "색상을 실시간으로 조정하거나 테마 애드온 관리"]),
    ("settings", ["Pengaturan", "Settings", "設定", "Tetapan", "Ajustes", "设置", "설정"]),
    ("appearance", ["Tampilan", "Appearance", "外観", "Penampilan", "Apariencia", "外观", "모양"]),
    ("language", ["Bahasa", "Language", "言語", "Bahasa", "Idioma", "语言", "언어"]),
    ("orientation", ["Orientasi layar", "Screen orientation", "画面の向き", "Orientasi skrin", "Orientación de pantalla", "屏幕方向", "화면 방향"]),
    ("play", ["Main", "Play", "プレイ", "Main", "Jugar", "运行", "플레이"]),
    ("close", ["Tutup", "Close", "閉じる", "Tutup", "Cerrar", "关闭", "닫기"]),
    ("cancel", ["Batal", "Cancel", "キャンセル", "Batal", "Cancelar", "取消", "취소"]),
    ("save", ["Simpan", "Save", "保存", "Simpan", "Guardar", "保存", "저장"]),
    ("open", ["Buka", "Open", "開く", "Buka", "Abrir", "打开", "열기"]),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_every_string() {
        for (key, row) in STRINGS {
            for (lang, _) in LANGUAGES {
                assert!(!tr_in(lang, key).is_empty(), "{lang} missing {key}");
            }
            assert_eq!(row.len(), LANGUAGES.len());
        }
        assert_eq!(tr_in("xx", "new_place"), "New Place");
        assert_eq!(tr_in("id", "unknown_key"), "unknown_key");
    }
}
