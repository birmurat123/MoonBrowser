//! Interface languages: the allowlist shared by settings validation, and the labels of the
//! native menus (main menu, tab menu, page context menu). English is the source language.

/// Supported interface language codes. Anything else falls back to "en".
pub const UI_LANGS: [&str; 12] = ["en", "tr", "es", "ja", "zh", "hi", "de", "fr", "pt", "ru", "ko", "it"];

/// Column order of [`MENU_LABELS`] translations (en and tr are passed inline by callers).
const COLS: [&str; 10] = ["es", "ja", "zh", "hi", "de", "fr", "pt", "ru", "ko", "it"];

pub fn is_ui_lang(code: &str) -> bool {
    UI_LANGS.contains(&code)
}

/// Exact-match allowlist check: returns the code if supported, otherwise "en".
pub fn sanitize_ui_lang(code: &str) -> String {
    if is_ui_lang(code) { code.to_string() } else { "en".to_string() }
}

/// Page-translation target: ASCII letters and '-' only (it is embedded in a script), max 10 chars,
/// at least 2 chars, otherwise "en".
pub fn sanitize_translate_lang(code: &str) -> String {
    let tl: String = code.chars().filter(|c| c.is_ascii_alphabetic() || *c == '-').take(10).collect();
    if tl.len() >= 2 { tl } else { "en".to_string() }
}

/// Native menu label in `lang`; unknown languages or labels fall back to English.
pub fn menu_label(lang: &str, en: &str, tr: &str) -> String {
    match lang {
        "en" => en.to_string(),
        "tr" => tr.to_string(),
        _ => COLS
            .iter()
            .position(|c| *c == lang)
            .and_then(|i| MENU_LABELS.iter().find(|(k, _)| *k == en).map(|(_, v)| v[i]))
            .unwrap_or(en)
            .to_string(),
    }
}

#[rustfmt::skip]
const MENU_LABELS: &[(&str, [&str; 10])] = &[
    ("New Tab", ["Nueva pestaña", "新しいタブ", "新标签页", "नया टैब", "Neuer Tab", "Nouvel onglet", "Nova guia", "Новая вкладка", "새 탭", "Nuova scheda"]),
    ("New Private Tab", ["Nueva pestaña privada", "新しいプライベートタブ", "新建无痕标签页", "नया निजी टैब", "Neuer privater Tab", "Nouvel onglet privé", "Nova guia privada", "Новая приватная вкладка", "새 비공개 탭", "Nuova scheda privata"]),
    ("New Ghost Window (Tor)", ["Nueva ventana fantasma (Tor)", "新しいゴーストウィンドウ (Tor)", "新建幽灵窗口 (Tor)", "नई घोस्ट विंडो (Tor)", "Neues Geisterfenster (Tor)", "Nouvelle fenêtre fantôme (Tor)", "Nova janela fantasma (Tor)", "Новое окно-призрак (Tor)", "새 고스트 창 (Tor)", "Nuova finestra fantasma (Tor)"]),
    ("Reopen Closed Tab", ["Reabrir pestaña cerrada", "閉じたタブを再度開く", "重新打开关闭的标签页", "बंद टैब फिर से खोलें", "Geschlossenen Tab wieder öffnen", "Rouvrir l'onglet fermé", "Reabrir guia fechada", "Открыть закрытую вкладку", "닫은 탭 다시 열기", "Riapri scheda chiusa"]),
    ("Quick Search / Commands", ["Búsqueda rápida / Comandos", "クイック検索 / コマンド", "快速搜索 / 命令", "त्वरित खोज / कमांड", "Schnellsuche / Befehle", "Recherche rapide / Commandes", "Pesquisa rápida / Comandos", "Быстрый поиск / Команды", "빠른 검색 / 명령", "Ricerca rapida / Comandi"]),
    ("Toggle Split Screen", ["Activar/desactivar pantalla dividida", "分割画面の切り替え", "切换分屏", "स्प्लिट स्क्रीन चालू/बंद", "Geteilten Bildschirm umschalten", "Activer/désactiver l'écran partagé", "Alternar tela dividida", "Разделённый экран вкл./выкл.", "화면 분할 전환", "Attiva/disattiva schermo diviso"]),
    ("Toggle Vertical Tabs", ["Activar/desactivar pestañas verticales", "垂直タブの切り替え", "切换垂直标签页", "वर्टिकल टैब चालू/बंद", "Vertikale Tabs umschalten", "Activer/désactiver les onglets verticaux", "Alternar guias verticais", "Вертикальные вкладки вкл./выкл.", "세로 탭 전환", "Attiva/disattiva schede verticali"]),
    ("Moon Control (RAM / CPU)", ["Moon Control (RAM / CPU)", "Moon Control (RAM / CPU)", "Moon Control (内存 / CPU)", "Moon Control (RAM / CPU)", "Moon Control (RAM / CPU)", "Moon Control (RAM / CPU)", "Moon Control (RAM / CPU)", "Moon Control (ОЗУ / ЦП)", "Moon Control (RAM / CPU)", "Moon Control (RAM / CPU)"]),
    ("Reader Mode", ["Modo lectura", "リーダーモード", "阅读模式", "रीडर मोड", "Lesemodus", "Mode lecture", "Modo de leitura", "Режим чтения", "읽기 모드", "Modalità lettura"]),
    ("Screenshot (Visible Area)", ["Captura de pantalla (área visible)", "スクリーンショット (表示範囲)", "截图 (可见区域)", "स्क्रीनशॉट (दिखाई देने वाला हिस्सा)", "Screenshot (sichtbarer Bereich)", "Capture d'écran (zone visible)", "Captura de tela (área visível)", "Снимок экрана (видимая область)", "스크린샷 (보이는 영역)", "Screenshot (area visibile)"]),
    ("Screenshot (Full Page)", ["Captura de pantalla (página completa)", "スクリーンショット (ページ全体)", "截图 (整个页面)", "स्क्रीनशॉट (पूरा पेज)", "Screenshot (ganze Seite)", "Capture d'écran (page entière)", "Captura de tela (página inteira)", "Снимок экрана (вся страница)", "스크린샷 (전체 페이지)", "Screenshot (pagina intera)"]),
    ("Translate Page", ["Traducir página", "ページを翻訳", "翻译页面", "पेज का अनुवाद करें", "Seite übersetzen", "Traduire la page", "Traduzir página", "Перевести страницу", "페이지 번역", "Traduci pagina"]),
    ("QR Code for This Page", ["Código QR de esta página", "このページの QR コード", "此页面的二维码", "इस पेज का QR कोड", "QR-Code für diese Seite", "Code QR de cette page", "Código QR desta página", "QR-код этой страницы", "이 페이지의 QR 코드", "Codice QR di questa pagina"]),
    ("Print / Save as PDF", ["Imprimir / Guardar como PDF", "印刷 / PDF として保存", "打印 / 另存为 PDF", "प्रिंट / PDF के रूप में सहेजें", "Drucken / Als PDF speichern", "Imprimer / Enregistrer en PDF", "Imprimir / Salvar como PDF", "Печать / Сохранить как PDF", "인쇄 / PDF로 저장", "Stampa / Salva come PDF"]),
    ("Bookmarks", ["Marcadores", "ブックマーク", "书签", "बुकमार्क", "Lesezeichen", "Favoris", "Favoritos", "Закладки", "북마크", "Segnalibri"]),
    ("History", ["Historial", "履歴", "历史记录", "इतिहास", "Verlauf", "Historique", "Histórico", "История", "방문 기록", "Cronologia"]),
    ("Downloads", ["Descargas", "ダウンロード", "下载", "डाउनलोड", "Downloads", "Téléchargements", "Downloads", "Загрузки", "다운로드", "Download"]),
    ("Password Vault", ["Bóveda de contraseñas", "パスワード保管庫", "密码保险库", "पासवर्ड वॉल्ट", "Passwort-Tresor", "Coffre-fort de mots de passe", "Cofre de senhas", "Хранилище паролей", "비밀번호 보관함", "Cassaforte password"]),
    ("Extensions", ["Extensiones", "拡張機能", "扩展程序", "एक्सटेंशन", "Erweiterungen", "Extensions", "Extensões", "Расширения", "확장 프로그램", "Estensioni"]),
    ("Gaming Hub", ["Centro de juegos", "ゲームハブ", "游戏中心", "गेमिंग हब", "Gaming-Hub", "Espace Jeux", "Central de Jogos", "Игровой центр", "게임 허브", "Hub Giochi"]),
    ("AI Hub", ["Centro de IA", "AIハブ", "AI 中心", "AI हब", "KI-Hub", "Espace IA", "Central de IA", "ИИ-центр", "AI 허브", "Hub IA"]),
    ("What's New", ["Novedades", "新機能", "新功能", "नया क्या है", "Neuigkeiten", "Nouveautés", "Novidades", "Что нового", "새로운 기능", "Novità"]),
    ("Sleep Inactive Tabs", ["Suspender pestañas inactivas", "非アクティブなタブをスリープ", "休眠闲置标签页", "निष्क्रिय टैब स्लीप करें", "Inaktive Tabs schlafen legen", "Mettre en veille les onglets inactifs", "Suspender guias inativas", "Усыпить неактивные вкладки", "비활성 탭 절전", "Sospendi schede inattive"]),
    ("Settings", ["Configuración", "設定", "设置", "सेटिंग्स", "Einstellungen", "Paramètres", "Configurações", "Настройки", "설정", "Impostazioni"]),
    ("Exit MoonBrowser", ["Salir de MoonBrowser", "MoonBrowser を終了", "退出 MoonBrowser", "MoonBrowser से बाहर निकलें", "MoonBrowser beenden", "Quitter MoonBrowser", "Sair do MoonBrowser", "Выйти из MoonBrowser", "MoonBrowser 종료", "Esci da MoonBrowser"]),
    ("Unpin Tab", ["Desfijar pestaña", "タブの固定を解除", "取消固定标签页", "टैब अनपिन करें", "Tab lösen", "Détacher l'onglet", "Desafixar guia", "Открепить вкладку", "탭 고정 해제", "Rimuovi scheda fissata"]),
    ("Pin Tab", ["Fijar pestaña", "タブを固定", "固定标签页", "टैब पिन करें", "Tab anheften", "Épingler l'onglet", "Fixar guia", "Закрепить вкладку", "탭 고정", "Fissa scheda"]),
    ("Unmute Tab", ["Activar sonido de la pestaña", "タブのミュートを解除", "取消标签页静音", "टैब की आवाज़ चालू करें", "Tab-Ton einschalten", "Réactiver le son de l'onglet", "Reativar som da guia", "Включить звук вкладки", "탭 음소거 해제", "Riattiva audio scheda"]),
    ("Mute Tab", ["Silenciar pestaña", "タブをミュート", "将标签页静音", "टैब म्यूट करें", "Tab stummschalten", "Couper le son de l'onglet", "Silenciar guia", "Отключить звук вкладки", "탭 음소거", "Disattiva audio scheda"]),
    ("Exit Split View", ["Salir de la vista dividida", "分割表示を終了", "退出分屏视图", "स्प्लिट व्यू से बाहर निकलें", "Geteilte Ansicht beenden", "Quitter la vue partagée", "Sair da visualização dividida", "Выйти из разделённого вида", "분할 보기 종료", "Esci dalla vista divisa"]),
    ("Open in Split View", ["Abrir en vista dividida", "分割表示で開く", "在分屏视图中打开", "स्प्लिट व्यू में खोलें", "In geteilter Ansicht öffnen", "Ouvrir en vue partagée", "Abrir em visualização dividida", "Открыть в разделённом виде", "분할 보기로 열기", "Apri nella vista divisa"]),
    ("Duplicate Tab", ["Duplicar pestaña", "タブを複製", "复制标签页", "टैब डुप्लिकेट करें", "Tab duplizieren", "Dupliquer l'onglet", "Duplicar guia", "Дублировать вкладку", "탭 복제", "Duplica scheda"]),
    ("Move Tab to New Window", ["Mover pestaña a una ventana nueva", "タブを新しいウィンドウに移動", "将标签页移至新窗口", "टैब को नई विंडो में ले जाएँ", "Tab in neues Fenster verschieben", "Déplacer l'onglet vers une nouvelle fenêtre", "Mover guia para nova janela", "Переместить вкладку в новое окно", "탭을 새 창으로 이동", "Sposta scheda in una nuova finestra"]),
    ("Add to Purple Cluster", ["Añadir al grupo morado", "紫のグループに追加", "添加到紫色分组", "बैंगनी समूह में जोड़ें", "Zur lila Gruppe hinzufügen", "Ajouter au groupe violet", "Adicionar ao grupo roxo", "Добавить в фиолетовую группу", "보라색 그룹에 추가", "Aggiungi al gruppo viola"]),
    ("Add to Red Cluster", ["Añadir al grupo rojo", "赤のグループに追加", "添加到红色分组", "लाल समूह में जोड़ें", "Zur roten Gruppe hinzufügen", "Ajouter au groupe rouge", "Adicionar ao grupo vermelho", "Добавить в красную группу", "빨간색 그룹에 추가", "Aggiungi al gruppo rosso"]),
    ("Add to Teal Cluster", ["Añadir al grupo turquesa", "ティールのグループに追加", "添加到青色分组", "हरे-नीले समूह में जोड़ें", "Zur türkisen Gruppe hinzufügen", "Ajouter au groupe turquoise", "Adicionar ao grupo turquesa", "Добавить в бирюзовую группу", "청록색 그룹에 추가", "Aggiungi al gruppo verde acqua"]),
    ("Add to Amber Cluster", ["Añadir al grupo ámbar", "琥珀色のグループに追加", "添加到琥珀色分组", "एम्बर समूह में जोड़ें", "Zur bernsteinfarbenen Gruppe hinzufügen", "Ajouter au groupe ambre", "Adicionar ao grupo âmbar", "Добавить в янтарную группу", "호박색 그룹에 추가", "Aggiungi al gruppo ambra"]),
    ("Remove from Cluster", ["Quitar del grupo", "グループから削除", "从分组中移除", "समूह से हटाएँ", "Aus Gruppe entfernen", "Retirer du groupe", "Remover do grupo", "Убрать из группы", "그룹에서 제거", "Rimuovi dal gruppo"]),
    ("Sleep Tab", ["Suspender pestaña", "タブをスリープ", "休眠标签页", "टैब स्लीप करें", "Tab schlafen legen", "Mettre l'onglet en veille", "Suspender guia", "Усыпить вкладку", "탭 절전", "Sospendi scheda"]),
    ("Disable in Settings", ["Desactivar en Ajustes", "設定でオフにする", "在设置中关闭", "सेटिंग्स में बंद करें", "In Einstellungen deaktivieren", "Désactiver dans les paramètres", "Desativar nas Configurações", "Отключить в настройках", "설정에서 끄기", "Disattiva nelle Impostazioni"]),
    ("Close Tab", ["Cerrar pestaña", "タブを閉じる", "关闭标签页", "टैब बंद करें", "Tab schließen", "Fermer l'onglet", "Fechar guia", "Закрыть вкладку", "탭 닫기", "Chiudi scheda"]),
    ("Close Other Tabs", ["Cerrar las demás pestañas", "他のタブを閉じる", "关闭其他标签页", "अन्य टैब बंद करें", "Andere Tabs schließen", "Fermer les autres onglets", "Fechar as outras guias", "Закрыть другие вкладки", "다른 탭 닫기", "Chiudi le altre schede"]),
    ("Close Tabs to the Right", ["Cerrar pestañas a la derecha", "右側のタブを閉じる", "关闭右侧标签页", "दाईं ओर के टैब बंद करें", "Tabs rechts schließen", "Fermer les onglets à droite", "Fechar guias à direita", "Закрыть вкладки справа", "오른쪽 탭 닫기", "Chiudi le schede a destra"]),
    ("Open link in background tab", ["Abrir enlace en una pestaña en segundo plano", "リンクをバックグラウンドタブで開く", "在后台标签页中打开链接", "लिंक को बैकग्राउंड टैब में खोलें", "Link in Hintergrund-Tab öffnen", "Ouvrir le lien dans un onglet en arrière-plan", "Abrir link em uma guia em segundo plano", "Открыть ссылку в фоновой вкладке", "백그라운드 탭에서 링크 열기", "Apri link in una scheda in background"]),
    ("Open link in Private tab", ["Abrir enlace en una pestaña privada", "リンクをプライベートタブで開く", "在无痕标签页中打开链接", "लिंक को निजी टैब में खोलें", "Link in privatem Tab öffnen", "Ouvrir le lien dans un onglet privé", "Abrir link em uma guia privada", "Открыть ссылку в приватной вкладке", "비공개 탭에서 링크 열기", "Apri link in una scheda privata"]),
    ("Search the web for selection", ["Buscar la selección en la web", "選択したテキストをウェブで検索", "在网上搜索所选内容", "चुने गए टेक्स्ट को वेब पर खोजें", "Auswahl im Web suchen", "Rechercher la sélection sur le Web", "Pesquisar a seleção na web", "Искать выделенное в интернете", "선택한 텍스트 웹에서 검색", "Cerca la selezione sul web"]),
    ("Translate page", ["Traducir página", "ページを翻訳", "翻译页面", "पेज का अनुवाद करें", "Seite übersetzen", "Traduire la page", "Traduzir página", "Перевести страницу", "페이지 번역", "Traduci pagina"]),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_twelve_codes_pass() {
        for code in ["en", "tr", "es", "ja", "zh", "hi", "de", "fr", "pt", "ru", "ko", "it"] {
            assert!(is_ui_lang(code), "{code}");
            assert_eq!(sanitize_ui_lang(code), code);
        }
        assert_eq!(UI_LANGS.len(), 12);
    }

    #[test]
    fn invalid_or_malicious_codes_fall_back_to_en() {
        for bad in [
            "", "zz", "EN", "Ja", "en-US", "zh-CN", "pt-BR", " es", "es ", "jp", "../tr", "..\\de",
            "es';alert(1);//", "<script>", "fr\0", "de\n", "ja/../../etc", "ko%00", "itx", "russian",
        ] {
            assert_eq!(sanitize_ui_lang(bad), "en", "{bad:?}");
        }
    }

    #[test]
    fn translate_target_is_stripped_to_safe_chars() {
        assert_eq!(sanitize_translate_lang("ja"), "ja");
        assert_eq!(sanitize_translate_lang("zh-CN"), "zh-CN");
        assert_eq!(sanitize_translate_lang("hi"), "hi");
        assert_eq!(sanitize_translate_lang("en';alert(1);//"), "enalert");
        assert_eq!(sanitize_translate_lang("x"), "en");
        assert_eq!(sanitize_translate_lang("'\";<>"), "en");
        assert!(sanitize_translate_lang("abcdefghijklmnop").len() <= 10);
    }

    #[test]
    fn menu_labels_translate_and_fall_back() {
        assert_eq!(menu_label("en", "Settings", "Ayarlar"), "Settings");
        assert_eq!(menu_label("tr", "Settings", "Ayarlar"), "Ayarlar");
        assert_eq!(menu_label("ja", "Settings", "Ayarlar"), "設定");
        assert_eq!(menu_label("es", "Close Tab", "Sekmeyi Kapat"), "Cerrar pestaña");
        assert_eq!(menu_label("de", "Close Other Tabs", "Diğer Sekmeleri Kapat"), "Andere Tabs schließen");
        assert_eq!(menu_label("tr", "Close Tabs to the Right", "Sağdaki Sekmeleri Kapat"), "Sağdaki Sekmeleri Kapat");
        assert_eq!(menu_label("zz", "Settings", "Ayarlar"), "Settings");
        assert_eq!(menu_label("de", "Unknown label", "Bilinmeyen"), "Unknown label");
    }

    #[test]
    fn settings_locale_files_include_required_keys_and_share_the_same_set() {
        const REQUIRED: &[&str] = &[
            "EasyPrivacy",
            "Privacy & Malware Filter Lists",
            "Dims the page around video players on demand; click or press Esc to restore.",
            "Adds a volume boost pill in the address bar; attaches Web Audio only above 100%.",
            "Automatically mutes background tabs when switching or playing foreground audio.",
            "Adds a clean dark article Reader Mode toggle in the address bar.",
            "Formats raw JSON pages into a dark collapsible tree with Copy JSON.",
            "Adds a quick address-bar & command-palette action to copy readable page Markdown.",
            "Turn off for instant transitions with zero animation overhead.",
            "Fit more tabs on screen with tighter padding.",
            "Pages are translated on this device first; nothing leaves your computer unless enabled.",
            "Reopens previous tabs asleep so startup stays instant.",
            "Stops deceptive popunder windows and unwanted ad redirects.",
            "Removes video ad overlays and skips ad breaks automatically.",
            "Blocks known phishing domains, malicious links, and revoked certificates.",
            "Displays speaker/mute buttons on tabs playing sound.",
            "Shows a pop-out PiP button when hovering over HTML5 videos.",
            "Detects login forms to offer autofill from your local encrypted Vault.",
        ];
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../src/locales");
        let mut baseline: Option<std::collections::BTreeSet<String>> = None;
        for lang in ["tr", "es", "ja", "zh", "hi", "de", "fr", "pt", "ru", "ko", "it"] {
            let raw = std::fs::read_to_string(root.join(format!("{lang}.js"))).unwrap_or_else(|e| panic!("{lang}: {e}"));
            let mut keys = std::collections::BTreeSet::new();
            for line in raw.lines() {
                let t = line.trim();
                if let Some(rest) = t.strip_prefix('"') {
                    if let Some(end) = rest.find("\":") {
                        keys.insert(rest[..end].replace("\\\"", "\""));
                    }
                }
            }
            for key in REQUIRED {
                assert!(keys.iter().any(|k| k == key), "{lang} missing {key}");
            }
            if let Some(base) = &baseline {
                assert_eq!(&keys, base, "{lang} key set differs from tr");
            } else {
                baseline = Some(keys);
            }
        }
    }

    #[test]
    fn menu_table_is_complete_and_unique() {
        for (i, (en, row)) in MENU_LABELS.iter().enumerate() {
            assert!(row.iter().all(|s| !s.trim().is_empty()), "{en}");
            assert!(MENU_LABELS[i + 1..].iter().all(|(k, _)| k != en), "duplicate {en}");
        }
        for c in COLS {
            assert!(is_ui_lang(c));
        }
    }
}
