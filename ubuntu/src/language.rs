use crate::{cs, gtk::*, info};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::CStr;
use std::ptr::null_mut;

pub const FILE: &str = "notch/language";
pub const OPTIONS: [(&str, &str, ()); 3] = [
    ("auto", "Automatic (system)", ()),
    ("vi", "Tiếng Việt", ()),
    ("en", "English", ()),
];

#[link(name = "glib-2.0")]
extern "C" {
    fn g_get_language_names() -> *const Str;
}
#[link(name = "gobject-2.0")]
extern "C" {
    fn g_object_weak_ref(object: Obj, notify: unsafe extern "C" fn(Obj, Obj), data: Obj);
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_menu_item_set_label(widget: Obj, label: Str);
}

thread_local! {
    static VI: Cell<bool> = const { Cell::new(false) };
    static WIDGETS: RefCell<HashMap<Obj, (&'static str, Property)>> = RefCell::new(HashMap::new());
}

#[derive(Clone, Copy)]
enum Property {
    Label,
    Tooltip,
    Menu,
}

fn is_vietnamese(choice: &str, system: &str) -> bool {
    match choice {
        "vi" => true,
        "en" => false,
        _ => system
            .split(['_', '-', '.', '@'])
            .next()
            .is_some_and(|s| s.eq_ignore_ascii_case("vi")),
    }
}

pub unsafe fn select(index: usize) {
    let languages = g_get_language_names();
    let locale = if languages.is_null() || (*languages).is_null() {
        ""
    } else {
        CStr::from_ptr(*languages).to_str().unwrap_or_default()
    };
    VI.with(|cell| cell.set(is_vietnamese(OPTIONS[index].0, locale)));
    WIDGETS.with(|bindings| {
        for (&widget, &(key, property)) in bindings.borrow().iter() {
            apply(widget, key, property);
        }
    });
    crate::chirp::language_changed();
    crate::sound::language_changed();
    crate::focus::language_changed();
    crate::media::sleep::language_changed();
    crate::media::language_changed();
    crate::awake::language_changed();
}

pub fn vietnamese() -> bool {
    VI.with(Cell::get)
}

pub fn text(key: &str) -> &str {
    if !vietnamese() {
        return key;
    }
    match key {
        "Vietnamese input indicator" => "Chỉ báo bộ gõ tiếng Việt",
        "Show welcome on launch" => "Chào mừng khi khởi động",
        "Replay welcome" => "Xem lại lời chào",
        "Setup guide…" => "Hướng dẫn cài đặt…",
        "Welcome to Notch" => "Chào mừng tới Notch",
        "Get Started" => "Bắt đầu",
        "Projects" => "Dự án",
        "AI usage" => "Mức dùng AI",
        "Show AI usage tab" => "Hiện tab mức dùng AI",
        "Claude usage" => "Mức dùng Claude",
        "Network connection alerts" => "Thông báo kết nối mạng",
        "No Internet connection" => "Mất kết nối Internet",
        "Connect to Wi-Fi, Ethernet, or Personal Hotspot to continue." => "Kết nối Wi-Fi, Ethernet hoặc Điểm truy cập cá nhân để tiếp tục.",
        "Back online" => "Đã có mạng lại",
        "Using Wi-Fi." => "Đang dùng Wi-Fi.",
        "Using Ethernet." => "Đang dùng mạng dây.",
        "Your Internet connection is back." => "Kết nối Internet đã ổn.",
        "Show live activities" => "Hiện hoạt động trực tiếp",
        "Live activities" => "Hoạt động trực tiếp",
        "Clear all" => "Gỡ hết",
        "Completed" => "Hoàn tất",
        "Done" => "Xong",
        "Failed" => "Lỗi",
        "Exit code" => "Mã thoát",
        "Automatic (system)" => "Tự động (theo hệ thống)",
        "Action layout" => "Bố trí thao tác",
        "Keep awake" => "Giữ máy thức",
        "Focus timer" => "Hẹn giờ tập trung",
        "Quit" => "Thoát",
        "Left column" => "Cột trái",
        "Right column" => "Cột phải",
        "Toolbar" => "Thanh công cụ",
        "Hidden" => "Ẩn",
        "Move earlier" => "Đưa lên trước",
        "Move later" => "Đưa ra sau",
        "Reset" => "Đặt lại",
        "Arrange actions…" => "Sắp xếp thao tác…",
        "Drag onto an action to insert or swap. Drop on + to append." => "Kéo lên một nút để chèn hoặc đổi chỗ. Thả lên dấu + để thêm vào cuối.",
        "Column full. Drop onto an action to swap." => "Cột đã đầy. Thả lên một nút để đổi chỗ.",
        "Could not save the action layout." => "Không lưu được bố trí nút.",
        "Display" => "Màn hình",
        "All screens (synced)" => "Tất cả màn hình (đồng bộ)",
        "Primary display" => "Màn hình chính",
        "Display under pointer" => "Màn hình có con trỏ",
        "Highlight the words as they're sung (K)" => "Tô từng chữ theo nhạc (K)",
        "Turn karaoke off (K)" => "Tắt karaoke (K)",
        "This song has no synced lyrics" => "Bài này chưa có lời đồng bộ theo nhạc",
        "Full-screen lyrics" => "Lời bài hát toàn màn hình",
        "Close (Esc)" => "Đóng (Esc)",
        "Lyrics" => "Lời bài hát",
        "Look up lyrics on LRCLIB" => "Tra lời bài hát qua LRCLIB",
        "Looking up lyrics…" => "Đang tìm lời bài hát…",
        "No lyrics available" => "Chưa có lời bài hát",
        "Language" => "Ngôn ngữ",
        "All day" => "Cả ngày",
        "Untitled event" => "Sự kiện chưa có tên",
        "today" => "hôm nay",
        "Today" => "Hôm nay",
        "Previous week" => "Tuần trước",
        "Next week" => "Tuần sau",
        "Previous" => "Trước",
        "Next" => "Tiếp",
        "Back to month" => "Về lịch tháng",
        "Show events" => "Xem sự kiện",
        "Loading calendar…" => "Đang tải lịch…",
        "Calendar service unavailable" => "Dịch vụ lịch không khả dụng",
        "Nothing planned ✌︎" => "Chưa có lịch ✌︎",
        "No more events today" => "Hôm nay không còn sự kiện",
        "No events" => "Không có sự kiện",
        "Could not open the meeting link" => "Không thể mở liên kết cuộc họp",
        "Join" => "Tham gia",
        "Audio devices" => "Thiết bị âm thanh",
        "Choose audio devices" => "Chọn thiết bị âm thanh",
        "Output" => "Đầu ra",
        "Input" => "Đầu vào",
        "Mic" => "Micrô",
        "Mute" => "Tắt tiếng",
        "Unmute" => "Bật tiếng",
        "Off" => "Tắt",
        "No app is playing audio." => "Chưa có ứng dụng phát âm thanh.",
        "Audio service unavailable." => "Dịch vụ âm thanh không khả dụng.",
        "Connecting to audio service…" => "Đang kết nối dịch vụ âm thanh…",
        "Settings" => "Cài đặt",
        "Music" => "Nhạc",
        "Mirror" | "Camera mirror" => "Gương",
        "● Snap" => "● Chụp",
        "Printing…" => "Đang in…",
        "Instant photo saved to Pictures and Files" => "Đã lưu ảnh lấy liền vào Ảnh và khay tệp",
        "Instant photo saved to Pictures" => "Đã lưu ảnh lấy liền vào Ảnh",
        "Could not save the instant photo" => "Không lưu được ảnh lấy liền",
        "No more meetings today" => "Hôm nay hết họp rồi",
        "Happening now" => "Đang diễn ra",
        "Move a little to your left" => "Dịch sang trái một chút",
        "Move a little to your right" => "Dịch sang phải một chút",
        "Face sits high in the frame" => "Mặt hơi cao trong khung",
        "Raise the camera to eye level" => "Nâng camera ngang tầm mắt",
        "Move back a little" => "Lùi ra xa một chút",
        "Move closer" => "Ngồi gần lại",
        "Can't see your face" => "Chưa thấy mặt bạn",
        "Your face is dark" => "Mặt hơi tối",
        "Brighter" => "Đèn mạnh hơn",
        "Brushwork" => "Nét cọ",
        "Paint my portrait" => "Chụp chân dung",
        "Portrait saved to Pictures and Files" => "Đã lưu chân dung vào Ảnh và khay tệp",
        "Portrait saved to Pictures" => "Đã lưu chân dung vào Ảnh",
        "Could not save the portrait" => "Không lưu được chân dung",
        "Sound" => "Âm thanh",
        "System" => "Hệ thống",
        "Turn on the camera" => "Bật camera",
        "Camera unavailable. Try again" => "Camera không khả dụng. Thử lại",
        "Flip: true view" => "Lật: ảnh thật",
        "Flip: mirror" => "Lật: ảnh gương",
        "Turn off the camera" => "Tắt camera",
        "Ready for the call?" => "Sẵn sàng gọi chưa?",
        "Check your camera before a call." => "Kiểm tra camera trước cuộc gọi.",
        "Check yourself before the call" => "Soi gương trước cuộc gọi",
        "8-bit selfie" => "Ảnh 8-bit",
        "Save avatar" => "Lưu ảnh đại diện",
        "Avatar saved to Pictures and Files" => "Đã lưu ảnh đại diện vào Ảnh và Khay tệp",
        "Avatar saved to Pictures" => "Đã lưu ảnh đại diện vào Ảnh",
        "Could not save the avatar" => "Không thể lưu ảnh đại diện",
        "Edge light" => "Đèn viền",
        "Light: Soft" => "Đèn: dịu",
        "Light: Medium" => "Đèn: vừa",
        "Light: Strong" => "Đèn: mạnh",
        "Cycle the screen edge light" => "Đổi mức sáng đèn viền",
        "Calendar" => "Lịch",
        "Expand Notch" => "Mở rộng Notch",
        "File shelf" => "Khay tệp",
        "Focus" => "Tập trung",
        "Break" => "Nghỉ",
        "Focus session complete" => "Đã hoàn thành phiên tập trung",
        "Break complete" => "Đã hết giờ nghỉ",
        "Take a 5-minute break" => "Nghỉ 5 phút",
        "Cancel session" => "Hủy phiên",
        "Pause" => "Tạm dừng",
        "Resume" => "Tiếp tục",
        "Could not save Focus timer" => "Không thể lưu hẹn giờ tập trung",
        "Sleep timer" => "Hẹn giờ ngủ",
        "Cancel timer" => "Hủy hẹn giờ",
        "After this song" => "Sau bài này",
        "Add 15 minutes" => "Thêm 15 phút",
        "Fading out…" => "Đang giảm âm lượng…",
        "min" => "phút",
        "Nothing playing" => "Chưa phát nhạc",
        "Start playback in a media app" => "Mở nhạc trong ứng dụng phát nhạc",
        "Album artwork" => "Bìa album",
        "Open" => "Mở",
        "Open player" => "Mở trình phát",
        "Play" => "Phát",
        "Shuffle" => "Phát ngẫu nhiên",
        "Shuffle on" => "Đang phát ngẫu nhiên",
        "Shuffle off" => "Đã tắt phát ngẫu nhiên",
        "Repeat" => "Lặp lại",
        "Repeat all" => "Lặp lại tất cả",
        "Repeat one" => "Lặp lại một bài",
        "Repeat off" => "Đã tắt lặp lại",
        "Seek" => "Tua",
        "Live" => "Trực tiếp",
        "Style" => "Giao diện",
        "Standard" => "Tiêu chuẩn",
        "Could not save player style" => "Không thể lưu giao diện trình phát",
        "Cassette tape" => "Băng cassette",
        "Click to open the player · drag sideways to seek" => "Nhấp để mở trình phát · kéo ngang để tua",
        "No tape" => "Chưa có băng",
        "SIDE A" => "MẶT A",
        "● Live" => "● Trực tiếp",
        "━   Live" => "━   Trực tiếp",
        "■ LIVE   ON AIR" => "■ TRỰC TIẾP",
        "LEVEL UP!" => "LÊN CẤP!",
        "Playing" => "Đang phát",
        "Paused" => "Đã tạm dừng",
        "Local time" => "Giờ địa phương",
        "Battery level" => "Mức pin",
        "Keep awake is off" => "Đã tắt giữ máy thức",
        "Keep awake is on" => "Đang giữ máy thức",
        "Turn off" => "Tắt",
        "Until turned off" => "Cho đến khi tắt",
        "Until end of workday" => "Đến hết giờ làm",
        "Until an app quits…" => "Đến khi ứng dụng thoát…",
        "Options" => "Tùy chọn",
        "End of workday…" => "Giờ kết thúc làm việc…",
        "Stop at 10% battery" => "Dừng khi pin còn 10%",
        "End of workday (HH:MM)" => "Giờ kết thúc làm việc (HH:MM)",
        "Enter a time from 00:00 to 23:59" => "Nhập giờ từ 00:00 đến 23:59",
        "No running desktop apps" => "Không có ứng dụng đang chạy",
        "The application is no longer available" => "Ứng dụng không còn khả dụng",
        "Desktop inhibition unavailable" => "Không thể giữ máy thức",
        "Unable to watch this application" => "Không thể theo dõi ứng dụng này",
        "Keep awake ends soon" => "Sắp hết thời gian giữ máy thức",
        "Keep awake time is up" => "Đã hết thời gian giữ máy thức",
        "Awake until turned off" => "Giữ máy thức cho đến khi tắt",
        "Lid closed" => "Đã đóng nắp máy",
        "Battery at 10% or less" => "Pin còn 10% hoặc thấp hơn",
        "minutes" => "phút",
        "hour" => "giờ",
        "hours" => "giờ",
        "Cleaning keyboard · Click or press Esc 5 times to unlock" => "Đang vệ sinh bàn phím · Nhấp hoặc nhấn Esc 5 lần để mở khóa",
        "Keyboard lock unavailable · Click to dismiss" => "Không thể khóa bàn phím · Nhấp để đóng",
        "Keyboard locked. Automatically unlocks in three minutes." => "Đã khóa bàn phím. Tự mở khóa sau ba phút.",
        "Smart hover" => "Di chuột thông minh",
        "Open immediately" => "Mở ngay",
        "Hover for 0.15 seconds" => "Di chuột trong 0,15 giây",
        "Hover for 0.3 seconds" => "Di chuột trong 0,3 giây",
        "Hover for 0.5 seconds" => "Di chuột trong 0,5 giây",
        "Click only" => "Chỉ mở khi nhấp",
        crate::media::wings::hud::SETTING => "Âm lượng và độ sáng trên notch",
        crate::media::wings::caps::SETTING => "Báo phím Caps Lock",
        "Battery notifications" => "Thông báo pin",
        "Charging paused" => "Đã tạm dừng sạc",
        "Fully charged" => "Pin đã đầy",
        "Battery low" => "Pin yếu",
        "Plugged in" => "Đã cắm sạc",
        "Expanded size" => "Kích thước khi mở",
        "Compact" => "Gọn",
        "Regular" => "Vừa",
        "Large" => "Rộng",
        crate::media::wings::accent::MENU => "Màu nhạc",
        crate::media::wings::accent::USE_ART => "Dùng màu bìa album",
        crate::media::wings::accent::PICK => "Chọn màu cố định…",
        "Bank QR" => "Mã QR nhận tiền",
        "Bank account" => "Số tài khoản",
        "Receiving bank" => "Ngân hàng nhận",
        "Amount in VND (optional)" => "Số tiền VND (tùy chọn)",
        "Generate QR" => "Tạo mã QR",
        "Enter a valid account number and a positive whole VND amount, or leave the amount blank." => "Nhập số tài khoản hợp lệ và số tiền VND nguyên dương, hoặc để trống số tiền.",
        "Could not display QR code." => "Không thể hiện mã QR.",
        "Amount chosen by sender" => "Người chuyển tự nhập số tiền",
        "Biometric unlock" => "Mở khóa bằng sinh trắc học",
        "Use the local lock screen for biometric unlock. This remote desktop session uses its own sign-in." => "Hãy dùng màn hình khóa cục bộ để mở khóa bằng sinh trắc học. Phiên điều khiển từ xa dùng phương thức đăng nhập riêng.",
        "No supported fingerprint reader is available through fprintd. Use the sign-in methods offered by your desktop." => "fprintd chưa báo có đầu đọc vân tay tương thích. Dùng phương thức đăng nhập do môi trường desktop cung cấp.",
        "A fingerprint reader is available. Open Users in System Settings, select Fingerprint Login and follow the enrollment steps. Your desktop handles local unlock." => "Đã tìm thấy đầu đọc vân tay. Mở Người dùng trong Cài đặt hệ thống, chọn Đăng nhập bằng vân tay và làm theo hướng dẫn. Hệ điều hành xử lý mở khóa cục bộ.",
        "Open Users settings" => "Mở cài đặt Người dùng",
        "Configure fingerprint login through your desktop's account settings." => "Thiết lập đăng nhập bằng vân tay trong phần tài khoản của môi trường desktop.",
        crate::push::SETTING_LABEL => "Hiện thông báo từ script",
        "Album artwork glow" => "Ánh sáng từ bìa album",
        "Left wing" => "Cánh trái",
        "Right wing" => "Cánh phải",
        "Automatic" => "Tự động",
        "Album art" => "Bìa album",
        "Music bars" => "Thanh nhạc",
        "System metrics" => "Chỉ số hệ thống",
        "Memory" => "Bộ nhớ",
        "Network" => "Mạng",
        "Disk" => "Ổ đĩa",
        "Temperature" => "Nhiệt độ",
        "Unavailable" => "Không khả dụng",
        "No interface" => "Không có kết nối mạng",
        "Sampling…" => "Đang đo…",
        "No battery" => "Không có pin",
        "Multiple batteries" => "Nhiều pin",
        "No CPU sensor" => "Không có cảm biến CPU",
        "CPU sensor" => "Cảm biến CPU",
        "Charging" => "Đang sạc",
        "Discharging" => "Đang dùng pin",
        "Not charging" => "Không sạc",
        "Full" => "Đã đầy",
        "Unknown" => "Không xác định",
        "logical cores" => "lõi logic",
        "GiB free" => "GiB trống",
        "Time" => "Giờ",
        "Battery" => "Pin",
        "Next meeting" => "Cuộc họp tiếp theo",
        "Nothing" => "Không hiển thị",
        "Open to" => "Mở vào thẻ",
        "Drop files, links, text or images here" => "Thả tệp, liên kết, văn bản hoặc ảnh vào đây",
        "Remove from shelf after" => "Tự gỡ sau",
        "Import screenshots" => "Nhập ảnh chụp màn hình",
        "Import new files from Pictures/Screenshots and clipboard captures from supported screenshot tools" => "Nhập ảnh chụp mới từ thư mục Ảnh và từ công cụ chụp màn hình có hỗ trợ bảng nhớ tạm",
        "Never" => "Không bao giờ",
        "1 day" => "1 ngày",
        "7 days" => "7 ngày",
        "30 days" => "30 ngày",
        "Add files" => "Thêm tệp",
        "Add files to shelf" => "Thêm tệp vào khay",
        "Add" => "Thêm",
        "Quick Look" => "Xem nhanh",
        "Share files" => "Chia sẻ tệp",
        "Share file" => "Chia sẻ tệp",
        "Copy files" => "Sao chép tệp",
        "File unavailable" => "Tệp không khả dụng",
        "Folder" => "Thư mục",
        "Preview unavailable" => "Không thể xem trước",
        "System preview" => "Xem trước bằng hệ thống",
        "Enter a gift key to verify it on this computer. All features are free." => "Nhập khóa quà tặng để xác minh ngay trên máy. Mọi tính năng đều miễn phí.",
        "Invalid gift key. Check the key and try again." => "Khóa không hợp lệ. Kiểm tra và thử lại.",
        "Could not save the change." => "Không lưu được thay đổi.",
        "Gift key for" => "Khóa tặng cho",
        "Remove key" => "Gỡ khóa",
        "Activate" => "Kích hoạt",
        "Close" => "Đóng",
        "Add files to the chest" => "Thêm tệp vào rương",
        "Add files to the painted shelf" => "Thêm tệp vào giỏ",
        "Add files to the tape shelf" => "Thêm tệp vào hộp băng",
        "Slot a tape in" => "Đặt băng vào hộp",
        "Drop it in the case!" => "Thả vào hộp băng!",
        "Slot a tape in · drag files onto the notch" => "Đặt băng vào hộp · kéo tệp lên Notch",
        "Drag items out to use them elsewhere." => "Kéo tệp ra ngoài để dùng ở nơi khác.",
        "Drop here" => "Thả vào đây",
        "Drop it in the basket" => "Thả vào giỏ",
        "Drag files onto the notch" => "Kéo tệp lên Notch",
        "Drag out to drop anywhere." => "Kéo ra để thả ở nơi khác.",
        "Drop it in the chest!" => "Thả vào rương!",
        "Drag items here to stash them" => "Kéo tệp vào rương",
        "A selected file is unavailable." => "Một tệp đã chọn không khả dụng.",
        "Choose an existing local file or folder." => "Chọn một tệp hoặc thư mục có trên máy.",
        "Could not copy the files." => "Không thể sao chép tệp.",
        "Could not import this drop." => "Không thể nhập nội dung vừa thả.",
        "Could not open this file." => "Không thể mở tệp này.",
        "Could not read the saved shelf." => "Không thể đọc khay tệp đã lưu.",
        "Could not remove the file from the shelf." => "Không thể gỡ tệp khỏi khay.",
        "Could not remove the selected shelf entries." => "Không thể gỡ các mục đã chọn khỏi khay.",
        "Could not save shelf expiry." => "Không thể lưu thời hạn của khay.",
        "Could not save the new file location." => "Không thể lưu vị trí mới của tệp.",
        "Could not save the shelf." => "Không thể lưu khay tệp.",
        "Could not watch the screenshot folder." => "Không thể theo dõi thư mục ảnh chụp.",
        "Could not save screenshot import settings." => "Không thể lưu tùy chọn nhập ảnh chụp.",
        "Files copied." => "Đã sao chép tệp.",
        "Install GNOME Sushi to preview this file type." => "Cài GNOME Sushi để xem trước loại tệp này.",
        "Original file is unavailable." => "Tệp gốc không khả dụng.",
        "Select a file to preview." => "Chọn tệp để xem trước.",
        "Select files to share." => "Chọn tệp để chia sẻ.",
        "The sharing application could not open." => "Không thể mở ứng dụng chia sẻ.",
        "Last used tab" => "Thẻ dùng gần nhất",
        "Music and calendar" => "Nhạc và lịch",
        "Tab order…" => "Thứ tự thẻ…",
        "Tab order" => "Thứ tự thẻ",
        "Desktop pet" => "Thú cưng trên desktop",
        "Show desktop cat" => "Hiện mèo trên desktop",
        "Coat" => "Màu lông",
        "Cat size" => "Kích thước mèo",
        "Classic Black" => "Mèo đen",
        "Show notch pet" => "Hiện thú cưng ở notch",
        "Pet the mascot" => "Vuốt ve thú cưng",
        "Clean keyboard" => "Vệ sinh bàn phím",
        "Collapse Notch" => "Thu gọn Notch",
        "Quit Notch" => "Thoát Notch",
        "Restore defaults" => "Khôi phục mặc định",
        "Move left" => "Sang trái",
        "Move right" => "Sang phải",
        "Cancel" => "Hủy",
        "Save" => "Lưu",
        "Drag the tabs, or select one and use Move left or Move right." => {
            "Kéo các thẻ hoặc chọn một thẻ rồi nhấn Sang trái hoặc Sang phải."
        }
        "Could not save the tab order." => "Không thể lưu thứ tự thẻ.",
        _ => key,
    }
}

unsafe fn apply(widget: Obj, key: &str, property: Property) {
    match property {
        Property::Label => gtk_label_set_text(widget, cs(text(key)).as_ptr()),
        Property::Tooltip => info(widget, text(key)),
        Property::Menu => gtk_menu_item_set_label(widget, cs(text(key)).as_ptr()),
    }
}
unsafe extern "C" fn destroyed(_: Obj, widget: Obj) {
    let _ = WIDGETS.try_with(|bindings| bindings.borrow_mut().remove(&widget));
}
unsafe fn bind(widget: Obj, key: &'static str, property: Property) {
    WIDGETS.with(|bindings| {
        if bindings
            .borrow_mut()
            .insert(widget, (key, property))
            .is_none()
        {
            g_object_weak_ref(widget, destroyed, null_mut());
        }
    });
    apply(widget, key, property);
}
pub unsafe fn label(widget: Obj, key: &'static str) {
    bind(widget, key, Property::Label);
}
pub unsafe fn tooltip(widget: Obj, key: &'static str) {
    bind(widget, key, Property::Tooltip);
}
pub unsafe fn menu(widget: Obj, key: &'static str) {
    bind(widget, key, Property::Menu);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_and_system_preferences() {
        assert!(is_vietnamese("auto", "vi_VN.UTF-8"));
        assert!(is_vietnamese("unknown", "vi-VN"));
        assert!(!is_vietnamese("auto", "vir"));
        assert!(is_vietnamese("vi", "C"));
        assert!(!is_vietnamese("en", "vi_VN"));
    }
}
