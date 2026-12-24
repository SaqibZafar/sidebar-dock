//! The few texts only the Mac version has, in the dock's languages.
pub const ROOM: usize = 0;
pub const HINT: usize = 1;
pub const TITLE: usize = 2;
pub const WHY: usize = 3;
pub const GO: usize = 4;
pub const LATER: usize = 5;
const T: [(&str, [&str; 6]); 16] = [
    ("en", ["Other windows make room", "macOS needs your permission. Click to allow.", "Let other windows make room?", "So that no window ends up under the dock, Sidebar Dock moves and narrows other apps' windows. macOS needs your permission for that.\n\nClick Continue, then Open System Settings, and switch on Sidebar Dock under Accessibility.", "Continue", "Not now"]),
    ("ar", ["إفساح المجال من النوافذ الأخرى", "يحتاج macOS إلى إذنك. انقر للسماح.", "هل تفسح النوافذ الأخرى المجال؟", "حتى لا تختفي أي نافذة تحت الشريط، ينقل Sidebar Dock نوافذ التطبيقات الأخرى ويضيّقها. يحتاج macOS إلى إذنك لذلك.\n\nانقر على متابعة، ثم افتح إعدادات النظام، وفعّل Sidebar Dock ضمن تسهيلات الاستخدام.", "متابعة", "ليس الآن"]),
    ("ur", ["دوسری ونڈوز جگہ بنائیں", "macOS کو آپ کی اجازت چاہیے۔ اجازت کے لیے کلک کریں۔", "دوسری ونڈوز کو جگہ بنانے دیں؟", "تاکہ کوئی ونڈو ڈاک کے نیچے نہ چھپے، Sidebar Dock دوسری ایپس کی ونڈوز کو ہٹاتا اور تنگ کرتا ہے۔ اس کے لیے macOS کو آپ کی اجازت چاہیے۔\n\nجاری رکھیں پر کلک کریں، پھر سسٹم سیٹنگز کھولیں اور Accessibility میں Sidebar Dock کو آن کریں۔", "جاری رکھیں", "ابھی نہیں"]),
    ("fa", ["جا باز کردن پنجره‌های دیگر", "macOS به اجازه شما نیاز دارد. برای اجازه کلیک کنید.", "پنجره‌های دیگر جا باز کنند؟", "برای این‌که هیچ پنجره‌ای زیر نوار نماند، Sidebar Dock پنجره‌های برنامه‌های دیگر را جابه‌جا و باریک می‌کند. macOS برای این کار به اجازه شما نیاز دارد.\n\nروی ادامه کلیک کنید، سپس تنظیمات سیستم را باز کنید و Sidebar Dock را در بخش Accessibility روشن کنید.", "ادامه", "اکنون نه"]),
    ("tr", ["Diğer pencereler yer açsın", "macOS izninizi istiyor. Buraya tıklayın.", "Diğer pencereler yer açsın mı?", "Hiçbir pencere çubuğun altında kalmasın diye Sidebar Dock diğer uygulamaların pencerelerini taşır ve daraltır. macOS bunun için izninizi ister.\n\nDevam'a tıklayın, Sistem Ayarları'nı açın ve Erişilebilirlik altında Sidebar Dock'u açın.", "Devam", "Şimdi değil"]),
    ("id", ["Jendela lain memberi ruang", "macOS perlu izin Anda. Klik untuk mengizinkan.", "Biarkan jendela lain memberi ruang?", "Agar tidak ada jendela yang tertutup dok, Sidebar Dock memindahkan dan menyempitkan jendela aplikasi lain. macOS memerlukan izin Anda untuk itu.\n\nKlik Lanjutkan, buka Pengaturan Sistem, lalu aktifkan Sidebar Dock di Aksesibilitas.", "Lanjutkan", "Nanti saja"]),
    ("ms", ["Tetingkap lain memberi ruang", "macOS perlukan kebenaran anda. Klik di sini.", "Biarkan tetingkap lain memberi ruang?", "Supaya tiada tetingkap terselindung di bawah dok, Sidebar Dock mengalih dan mengecilkan tetingkap aplikasi lain. macOS memerlukan kebenaran anda untuk itu.\n\nKlik Teruskan, buka Tetapan Sistem, kemudian hidupkan Sidebar Dock di bawah Kebolehcapaian.", "Teruskan", "Bukan sekarang"]),
    ("bn", ["অন্য উইন্ডো জায়গা ছাড়বে", "macOS-এর আপনার অনুমতি দরকার। ক্লিক করুন।", "অন্য উইন্ডো জায়গা ছাড়বে?", "কোনো উইন্ডো যেন ডকের নিচে না পড়ে, সেজন্য Sidebar Dock অন্য অ্যাপের উইন্ডো সরায় ও সরু করে। এর জন্য macOS-এর আপনার অনুমতি দরকার।\n\nচালিয়ে যান-এ ক্লিক করুন, তারপর সিস্টেম সেটিংস খুলে Accessibility-তে Sidebar Dock চালু করুন।", "চালিয়ে যান", "এখন নয়"]),
    ("hi", ["दूसरी विंडो जगह दें", "macOS को आपकी अनुमति चाहिए। क्लिक करें।", "दूसरी विंडो को जगह देने दें?", "ताकि कोई विंडो डॉक के नीचे न छिपे, Sidebar Dock दूसरे ऐप की विंडो को खिसकाता और सँकरा करता है। इसके लिए macOS को आपकी अनुमति चाहिए।\n\nजारी रखें पर क्लिक करें, फिर सिस्टम सेटिंग खोलें और Accessibility में Sidebar Dock चालू करें।", "जारी रखें", "अभी नहीं"]),
    ("fr", ["Les fenêtres laissent la place", "macOS a besoin de votre accord. Cliquez ici.", "Les autres fenêtres laissent-elles la place ?", "Pour qu'aucune fenêtre ne se retrouve sous la barre, Sidebar Dock déplace et rétrécit les fenêtres des autres apps. macOS a besoin de votre accord.\n\nCliquez sur Continuer, ouvrez les Réglages Système, puis activez Sidebar Dock dans Accessibilité.", "Continuer", "Plus tard"]),
    ("es", ["Las ventanas dejan sitio", "macOS necesita tu permiso. Haz clic para darlo.", "¿Que las demás ventanas dejen sitio?", "Para que ninguna ventana quede debajo de la barra, Sidebar Dock mueve y estrecha las ventanas de otras apps. macOS necesita tu permiso para ello.\n\nHaz clic en Continuar, abre Ajustes del Sistema y activa Sidebar Dock en Accesibilidad.", "Continuar", "Ahora no"]),
    ("de", ["Andere Fenster machen Platz", "macOS braucht deine Erlaubnis. Hier klicken.", "Sollen andere Fenster Platz machen?", "Damit kein Fenster unter der Leiste verschwindet, verschiebt und verschmälert Sidebar Dock die Fenster anderer Apps. macOS braucht dafür deine Erlaubnis.\n\nKlicke auf Weiter, öffne die Systemeinstellungen und schalte Sidebar Dock unter Bedienungshilfen ein.", "Weiter", "Nicht jetzt"]),
    ("pt", ["Outras janelas abrem espaço", "O macOS precisa de permissão. Clique aqui.", "Outras janelas devem abrir espaço?", "Para que nenhuma janela fique sob a barra, o Sidebar Dock move e estreita as janelas de outros apps. O macOS precisa da sua permissão para isso.\n\nClique em Continuar, abra os Ajustes do Sistema e ative o Sidebar Dock em Acessibilidade.", "Continuar", "Agora não"]),
    ("ru", ["Другие окна уступают место", "macOS нужно ваше разрешение. Нажмите здесь.", "Пусть другие окна уступают место?", "Чтобы окна не оказывались под панелью, Sidebar Dock сдвигает и сужает окна других приложений. Для этого macOS нужно ваше разрешение.\n\nНажмите «Продолжить», откройте Системные настройки и включите Sidebar Dock в разделе «Универсальный доступ».", "Продолжить", "Не сейчас"]),
    ("zh", ["其他窗口让出位置", "macOS 需要您的许可。点按以允许。", "让其他窗口让出位置？", "为了不让窗口被边栏挡住，Sidebar Dock 会移动并收窄其他 App 的窗口。macOS 需要您的许可。\n\n请点按“继续”，打开“系统设置”，然后在“辅助功能”中打开 Sidebar Dock。", "继续", "以后再说"]),
    ("ja", ["他のウインドウを避けさせる", "macOSの許可が必要です。クリックして許可。", "他のウインドウを避けさせますか？", "ウインドウがドックの下に隠れないように、Sidebar Dockは他のアプリのウインドウを動かし、幅を縮めます。それにはmacOSの許可が必要です。\n\n「続ける」をクリックし、システム設定を開いて、「アクセシビリティ」でSidebar Dockをオンにしてください。", "続ける", "今はしない"]),
];
/// A text in the language with this code.
pub fn word(lang: &str, which: usize) -> &'static str { T.iter().find(|l| l.0 == lang).unwrap_or(&T[0]).1[which] }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_language_has_them() {
        for (l, t) in crate::i18n::LANGS.iter().zip(&T) { assert_eq!(l.0, t.0); assert!(t.1.iter().all(|s| !s.is_empty()) && t.1[WHY].contains("\n\n")); }
    }
}
