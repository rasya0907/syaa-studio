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
    ("no_recent_sub", ["Place yang kamu buka dari Roblox muncul di sini, tinggal tap buat buka lagi.", "Places you open from Roblox will appear here for one-tap access.", "Robloxで開いたプレイスがここに表示されます。", "Place yang dibuka dari Roblox akan muncul di sini.", "Los lugares que abras de Roblox aparecerán aquí.", "从 Roblox 打开的场景会出现在这里。", "Roblox에서 연 플레이스가 여기에 표시됩니다."]),
    ("scroll_more", ["Geser ke bawah buat lihat tema lainnya", "Scroll down for more themes", "下にスクロールで他のテーマ", "Tatal ke bawah untuk tema lain", "Desliza para ver más temas", "向下滚动查看更多主题", "아래로 스크롤해 테마 더 보기"]),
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
    ("choose_theme_title", ["Pilih tema kamu", "Choose your theme", "テーマを選ぶ", "Pilih tema kamu", "Elige tu tema", "选择你的主题", "테마 선택"]),
    ("theme_live", ["Preview langsung di sini. Ganti kapan aja di Pengaturan.", "Live-previewed right here. Switch anytime in Settings.", "ここでプレビュー。設定でいつでも変更可能。", "Preview terus di sini. Tukar bila-bila masa di Tetapan.", "Vista previa en vivo. Cámbialo en Ajustes.", "实时预览。可在设置中随时切换。", "실시간 미리보기. 설정에서 언제든 변경."]),
    ("pick_layout", ["Pilih layout kamu", "Pick your layout", "レイアウトを選ぶ", "Pilih layout kamu", "Elige tu diseño", "选择布局", "레이아웃 선택"]),
    ("layout_sub", ["Kontrol sentuh buat HP, atau workspace Studio klasik lengkap.", "Choose touch-first controls or the full classic Studio workspace.", "タッチ操作か、クラシックなStudioワークスペースか。", "Kawalan sentuh untuk telefon, atau workspace Studio klasik penuh.", "Controles táctiles o el espacio clásico completo.", "触控优先，或完整经典工作区。", "터치 우선 또는 클래식 워크스페이스."]),
    ("graphics_preset", ["PRESET GRAFIS", "GRAPHICS PRESET", "グラフィックス", "PRESET GRAFIK", "GRÁFICOS", "图形预设", "그래픽 프리셋"]),
    ("sign_in_roblox", ["Masuk ke Roblox", "Sign in to Roblox", "Robloxにサインイン", "Log masuk Roblox", "Iniciar sesión en Roblox", "登录 Roblox", "Roblox 로그인"]),
    ("sign_in_sub", ["Buka place cloud, publish model, dan join Team Create.", "Open your cloud places, publish models, and join Team Create.", "クラウドプレイス、モデル公開、Team Create。", "Buka place cloud, publish model, join Team Create.", "Abre lugares, publica modelos y únete a Team Create.", "打开云场景、发布模型、加入 Team Create。", "클라우드 플레이스, 모델 게시, Team Create."]),
    ("signed_in", ["Kamu sudah masuk!", "You're signed in!", "サインイン済み！", "Kamu sudah log masuk!", "¡Ya iniciaste sesión!", "已登录！", "로그인 완료!"]),
    ("signed_in_sub", ["Place, plugin, dan publishing Roblox kamu siap.", "Your Roblox places, plugins, and publishing are ready.", "プレイス・プラグイン・公開の準備完了。", "Place, plugin dan publishing kamu sedia.", "Tus lugares, plugins y publicación están listos.", "你的场景、插件和发布已就绪。", "플레이스, 플러그인, 게시 준비 완료."]),
    ("next", ["Lanjut", "Next", "次へ", "Seterusnya", "Siguiente", "下一步", "다음"]),
    ("back", ["Kembali", "Back", "戻る", "Kembali", "Atrás", "返回", "뒤로"]),
    ("skip", ["Lewati", "Skip", "スキップ", "Langkau", "Omitir", "跳过", "건너뛰기"]),
    ("skip_now", ["Lewati dulu", "Skip for now", "今はスキップ", "Langkau dulu", "Omitir por ahora", "暂时跳过", "나중에"]),
    ("start_building", ["Mulai Bikin", "Start Building", "作成開始", "Mula Bina", "Empezar a crear", "开始创作", "만들기 시작"]),
    ("my_experiences", ["Experience Saya", "My Experiences", "マイExperience", "Experience Saya", "Mis experiencias", "我的 Experience", "내 Experience"]),
    ("sign_in_unlock", ["Masuk ke Roblox buat buka semua template.", "Sign in to Roblox to unlock all templates.", "全テンプレートにはサインインが必要です。", "Log masuk Roblox untuk buka semua templat.", "Inicia sesión para desbloquear plantillas.", "登录 Roblox 解锁全部模板。", "모든 템플릿을 열려면 로그인하세요."]),
    ("not_signed_in", ["Belum masuk", "Not signed in", "未サインイン", "Belum log masuk", "Sin sesión", "未登录", "로그인 안 됨"]),
    ("sign_in_places", ["Masuk buat buka place kamu", "Sign in to open your places", "プレイスを開くにはサインイン", "Log masuk untuk buka place kamu", "Inicia sesión para abrir tus lugares", "登录以打开你的场景", "플레이스를 열려면 로그인"]),
    ("sign_in_browser", ["Masuk lewat browser", "Sign in with your browser", "ブラウザでサインイン", "Log masuk melalui browser", "Iniciar sesión con tu navegador", "用浏览器登录", "브라우저로 로그인"]),
    ("sign_in_code", ["Masuk pakai kode", "Sign in with a code", "コードでサインイン", "Log masuk dengan kod", "Iniciar sesión con código", "用代码登录", "코드로 로그인"]),
    ("code_hint", ["Kode 6 digit muncul, konfirmasi di roblox.com dari browser yang sudah login.", "Shows a code to confirm on roblox.com, in the browser you're signed in to", "roblox.comでコードを確認してください。", "Kod untuk disahkan di roblox.com.", "Muestra un código para confirmar en roblox.com.", "在 roblox.com 确认代码。", "roblox.com에서 코드를 확인하세요."]),
    ("enter_code", ["Masukkan kode ini di Roblox", "Enter this code on Roblox", "このコードをRobloxに入力", "Masukkan kod ini di Roblox", "Ingresa este código en Roblox", "在 Roblox 输入此代码", "Roblox에 이 코드 입력"]),
    ("copy_code", ["Salin kode", "Copy code", "コードをコピー", "Salin kod", "Copiar código", "复制代码", "코드 복사"]),
    ("add_account", ["Tambah Akun", "Add account", "アカウント追加", "Tambah Akaun", "Añadir cuenta", "添加账号", "계정 추가"]),
    ("refresh_avatar", ["Segarkan Avatar", "Refresh Avatar", "アバター更新", "Segarkan Avatar", "Actualizar avatar", "刷新头像", "아바타 새로고침"]),
    ("refreshing_avatar", ["Menyegarkan avatar…", "Refreshing avatar…", "アバター更新中…", "Menyegarkan avatar…", "Actualizando avatar…", "正在刷新头像…", "아바타 새로고침 중…"]),
    ("sign_out", ["Keluar", "Sign out", "サインアウト", "Log keluar", "Cerrar sesión", "退出登录", "로그아웃"]),
    ("check_session", ["Periksa sesi lagi", "Check the session again", "セッションを再確認", "Semak sesi lagi", "Comprobar la sesión", "重新检查会话", "세션 다시 확인"]),
    ("open_roblox", ["Buka Roblox ↗", "Open Roblox ↗", "Robloxを開く ↗", "Buka Roblox ↗", "Abrir Roblox ↗", "打开 Roblox ↗", "Roblox 열기 ↗"]),
    ("studio_settings", ["Pengaturan Studio", "Studio Settings", "Studio設定", "Tetapan Studio", "Ajustes de Studio", "Studio 设置", "Studio 설정"]),
    ("search", ["Cari…", "Search…", "検索…", "Cari…", "Buscar…", "搜索…", "검색…"]),
    ("reset_all", ["Reset semua pengaturan", "Reset all settings", "すべてリセット", "Reset semua tetapan", "Restablecer todo", "重置全部设置", "모두 초기화"]),
    ("import_studio", ["Impor dari Studio…", "Import from Studio…", "Studioからインポート…", "Import dari Studio…", "Importar desde Studio…", "从 Studio 导入…", "Studio에서 가져오기…"]),
    ("mcp_general", ["Umum", "General", "一般", "Umum", "General", "通用", "일반"]),
    ("mcp_permissions", ["Izin", "Permissions", "権限", "Kebenaran", "Permisos", "权限", "권한"]),
    ("mcp_connect", ["Sambungkan", "Connect", "接続", "Sambung", "Conectar", "连接", "연결"]),
    ("mcp_activity", ["Aktivitas", "Activity", "アクティビティ", "Aktiviti", "Actividad", "活动", "활동"]),
    ("mcp_steps", ["1) Nyalakan server MCP  2) Pilih preset izin  3) Salin URL/JSON ke AI kamu, lalu approve. AI membaca batasannya lewat session_info.", "1) Turn the MCP server on  2) Pick a permission preset  3) Copy the URL/JSON into your AI, then approve. The AI reads its limits via session_info.", "1) MCPサーバーON 2) 権限プリセット 3) URL/JSONをコピーして承認。", "1) Hidupkan server MCP 2) Pilih preset kebenaran 3) Salin URL/JSON ke AI, approve.", "1) Activa MCP 2) Elige permisos 3) Copia URL/JSON a tu IA y aprueba.", "1) 开启 MCP 2) 选择权限预设 3) 复制 URL/JSON 到 AI 并批准。", "1) MCP 켜기 2) 권한 프리셋 3) URL/JSON 복사 후 승인."]),
    ("mcp_ai_desc", ["Sambungkan AI (Muse, ChatGPT, Gemini, Qwen, DeepSeek, dan lainnya) ke Syaa Studio lewat MCP. Panel yang sama dengan di editor: Umum, Izin, Sambungkan, Aktivitas — preset dan permission tersimpan dan tetap sama dari mana pun dibuka, tanpa harus buka place dulu.", "Connect an AI (Muse, ChatGPT, Gemini, Qwen, DeepSeek, and more) to Syaa Studio over MCP. The same panel as in the editor: General, Permissions, Connect, Activity — presets and permissions are saved and stay in sync wherever you open it, no place needed first.", "AIをMCPでSyaa Studioに接続。エディタと同じパネルで、設定は保存されます。", "Sambungkan AI ke Syaa Studio melalui MCP. Panel yang sama seperti dalam editor; preset dan kebenaran disimpan.", "Conecta una IA a Syaa Studio por MCP. El mismo panel que en el editor; los permisos se guardan.", "通过 MCP 将 AI 连接到 Syaa Studio。与编辑器相同的面板，权限会保存。", "MCP로 AI를 Syaa Studio에 연결하세요. 편집기와 같은 패널이며 권한이 저장됩니다."]),
    ("mcp_open_panel", ["Buka Panel MCP", "Open MCP Panel", "MCPパネルを開く", "Buka Panel MCP", "Abrir panel MCP", "打开 MCP 面板", "MCP 패널 열기"]),
    ("cat_appearance", ["Tampilan", "Appearance", "外観", "Penampilan", "Apariencia", "外观", "모양"]),
    ("cat_interface", ["Antarmuka", "Interface", "インターフェース", "Antara Muka", "Interfaz", "界面", "인터페이스"]),
    ("cat_performance", ["Performa", "Performance", "パフォーマンス", "Prestasi", "Rendimiento", "性能", "성능"]),
    ("cat_camera", ["Kamera", "Camera", "カメラ", "Kamera", "Cámara", "相机", "카메라"]),
    ("cat_script_editor", ["Scripting", "Script Editor", "スクリプト", "Scripting", "Scripting", "脚本", "스크립팅"]),
    ("cat_addons", ["Addon", "Addons", "アドオン", "Addon", "Complementos", "插件", "애드온"]),
    ("cat_plugins", ["Plugin", "Plugins", "プラグイン", "Plugin", "Plugins", "插件", "플러그인"]),
    ("cat_assets", ["Aset", "Assets", "アセット", "Aset", "Recursos", "资源", "에셋"]),
    ("cat_projects", ["Proyek", "Projects", "プロジェクト", "Projek", "Proyectos", "项目", "프로젝트"]),
    ("cat_team_create", ["Team Create", "Team Create", "Team Create", "Team Create", "Team Create", "Team Create", "Team Create"]),
    ("cat_physics", ["Fisika", "Physics", "物理", "Fizik", "Física", "物理", "물리"]),
    ("cat_play", ["Playtest", "Play", "プレイ", "Playtest", "Playtest", "试玩", "플레이"]),
    ("cat_data", ["Data", "Data", "データ", "Data", "Datos", "数据", "데이터"]),
    ("cat_diagnostics", ["Diagnostik", "Diagnostics", "診断", "Diagnostik", "Diagnóstico", "诊断", "진단"]),
    ("cat_updates", ["Update", "Updates", "アップデート", "Kemas Kini", "Actualizaciones", "更新", "업데이트"]),
    ("page_selection", ["Seleksi", "Selection", "選択", "Pemilihan", "Selección", "选择", "선택"]),
    ("page_network", ["Jaringan", "Network", "ネットワーク", "Rangkaian", "Red", "网络", "네트워크"]),
    ("page_rendering", ["Rendering", "Rendering", "レンダリング", "Rendering", "Renderizado", "渲染", "렌더링"]),
    ("reset_confirm_body", ["Reset semua pengaturan Studio ke default?", "Reset every Studio setting to its default?", "すべてのStudio設定をリセットしますか？", "Reset semua tetapan Studio ke default?", "¿Restablecer todos los ajustes de Studio?", "将所有 Studio 设置重置为默认？", "모든 Studio 설정을 기본값으로 초기화할까요?"]),
    ("new_script", ["Script Baru", "New Script", "新規スクリプト", "Script Baharu", "Nuevo script", "新建脚本", "새 스크립트"]),
    ("open", ["Buka", "Open", "開く", "Buka", "Abrir", "打开", "열기"]),
    ("exit_place", ["Keluar dari Place", "Exit Place", "プレイスを閉じる", "Keluar dari Place", "Salir del lugar", "退出场景", "플레이스 나가기"]),
    ("exit_app", ["Keluar Aplikasi", "Exit App", "アプリを終了", "Keluar Aplikasi", "Salir de la aplicación", "退出应用", "앱 종료"]),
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
