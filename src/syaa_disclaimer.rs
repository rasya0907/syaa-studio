//! Popup disclaimer Syaa Studio: tampil sekali saja saat pertama buka
//! setelah install (flag `syaa_disclaimer_seen` di settings, ditulis
//! sinkron + flush saat tombol ditekan), sesudah itu tidak muncul lagi.
//! Isinya pesan syaa: berat/enteng itu tergantung project map user
//! sendiri, bukan APK-nya. Khusus Android/iOS (isinya soal HP/APK).

use egui::RichText;

pub struct DisclaimerPopup {
    visible: bool,
}

impl DisclaimerPopup {
    pub fn start() -> Self {
        if !cfg!(any(target_os = "android", target_os = "ios")) {
            return DisclaimerPopup { visible: false };
        }
        // Test loop Android jangan diganggu popup (sama seperti Setup).
        #[cfg(target_os = "android")]
        if rustudio_core::android_ffi::is_test_loop() {
            return DisclaimerPopup { visible: false };
        }
        DisclaimerPopup {
            visible: !rustudio_core::rustudio_settings::syaa_disclaimer_seen(),
        }
    }

    /// Gambar popup bila belum pernah dibaca. Panggil sekali per frame.
    /// Balik `true` selama popup masih tampil, biar popup lain (update)
    /// bisa menunggu giliran dan tidak numpuk modal.
    pub fn show(&mut self, ctx: &egui::Context) -> bool {
        if !self.visible {
            return false;
        }
        let mut paham = false;
        // Liquid Glass sama seperti popup update: kaca navy transparan,
        // border pale tipis, radius besar, bayangan lembut. Mode Ringan:
        // solid navy, tanpa translucency/shadow.
        let lite = rustudio_core::rustudio_settings::lite_mode_active();
        let glass = egui::Frame::new()
            .fill(if lite {
                egui::Color32::from_rgb(10, 32, 74)
            } else {
                egui::Color32::from_rgba_unmultiplied(10, 32, 74, 235)
            })
            .stroke(egui::Stroke::new(
                1.0,
                egui::Color32::from_rgba_unmultiplied(166, 201, 228, 90),
            ))
            .corner_radius(24)
            .shadow(if lite {
                egui::Shadow::NONE
            } else {
                egui::Shadow {
                    offset: [0, 10],
                    blur: 32,
                    spread: 0,
                    color: egui::Color32::from_black_alpha(140),
                }
            })
            .inner_margin(egui::Margin::symmetric(22, 20));
        // Klik backdrop / Esc sengaja diabaikan: disclaimer ini sekali
        // saja, ditutup lewat tombolnya supaya benar-benar kebaca.
        egui::Modal::new(egui::Id::new("syaa_disclaimer_popup"))
            .frame(glass)
            .backdrop_color(egui::Color32::from_black_alpha(120))
            .show(ctx, |ui| {
                let rect = ctx.content_rect();
                let width = (rect.width() - 48.0).clamp(280.0, 420.0);
                ui.set_width(width);
                ui.vertical_centered(|ui| {
                    crate::icons::logo(ui, 56.0);
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new("Sebelum gas, baca ini dulu")
                            .size(20.0)
                            .strong()
                            .color(egui::Color32::from_rgb(220, 239, 252)),
                    );
                });
                ui.add_space(12.0);
                // Isi bisa scroll di layar kecil; tombol tetap di luar
                // scroll supaya selalu kelihatan dan bisa ditekan.
                let max_body = (rect.height() - 280.0).clamp(120.0, 380.0);
                egui::ScrollArea::vertical()
                    .max_height(max_body)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.set_width(width);
                        let body = egui::Color32::from_rgba_unmultiplied(220, 239, 252, 215);
                        for para in [
                            "Berat atau nggaknya tergantung project map kamu sendiri, \
                             bukan APK-nya. Kalau project map kamu gede, ya berat — \
                             jangan nyalahin APK-nya, salahin HP kamu sendiri.",
                            "Mesin Syaa Studio itu enteng karena dibangun pakai Rust. \
                             Kalau nggak mau berat, pakai project yang enteng.",
                            "Kecuali pas pakai AI tiba-tiba force close padahal \
                             script-nya enteng — itu baru lapor lewat menu Feedback.",
                        ] {
                            ui.label(RichText::new(para).size(13.5).color(body));
                            ui.add_space(10.0);
                        }
                    });
                ui.add_space(6.0);
                let btn = egui::Button::new(
                    RichText::new("Paham, gas!")
                        .size(14.0)
                        .strong()
                        .color(egui::Color32::WHITE),
                )
                .fill(egui::Color32::from_rgb(26, 63, 117))
                .stroke(egui::Stroke::new(
                    1.0,
                    egui::Color32::from_rgba_unmultiplied(220, 239, 252, 120),
                ))
                .corner_radius(16)
                .min_size(egui::vec2(width, 48.0));
                if ui.add(btn).clicked() {
                    paham = true;
                }
            });
        if paham {
            // Tulis flag + flush sinkron: app bisa di-kill kapan saja,
            // popup ini tidak boleh muncul lagi sesudah dibaca.
            rustudio_core::rustudio_settings::set_syaa_disclaimer_seen(true);
            self.visible = false;
            return false;
        }
        true
    }
}
