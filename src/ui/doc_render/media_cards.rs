use super::*;
use crate::platform;
use lava_core::{links::VaultPath, vault::checked_path};
use nsh_base::SliderValue;
use nsh_core::{
    ResizeMode,
    audio::{AudioEvent, PlayerSettings},
    element::ImageSrc,
};
use std::{path::PathBuf, time::Duration};

fn local(cx: RenderContext, url: &str) -> Option<PathBuf> {
    let base = cx.ws.active_tab()?;
    let path = VaultPath::resolve_from(&base, url).ok()?;
    let disk = checked_path(&cx.vault.root()?, &path).ok()?;
    disk.is_file().then_some(disk)
}

pub(super) fn image_info(cx: RenderContext, img: &md::LavaImage) -> Option<LightboxState> {
    let path = local(cx, &img.src);
    let src = if let Some(file) = &path {
        platform::file_url(file)
    } else if img.src.starts_with("https://") || img.src.starts_with("http://") {
        img.src.clone()
    } else {
        return None;
    };
    let file_size_bytes = path
        .as_ref()
        .and_then(|p| p.metadata().ok())
        .map(|m| m.len());
    let format_label = path
        .as_ref()
        .and_then(|p| p.extension()?.to_str())
        .or_else(|| {
            src.split(['?', '#'])
                .next()?
                .rsplit_once('.')
                .map(|(_, s)| s)
        })
        .map_or("图片".into(), str::to_ascii_uppercase);
    Some(LightboxState {
        src,
        alt: img.alt.clone(),
        file_size_bytes,
        format_label,
        index: 0,
        total: 1,
        zoom: 1.,
    })
}

pub(super) fn vector(src: String, _ratio: Signal<f32>) -> nsh_core::element::Image {
    // NSH’s svg() draws paths only. Document SVGs can also contain text and images.
    image(ImageSrc::from(src)).object_fit(ResizeMode::Contain)
}

type Dimensions = Signal<Option<(usize, i32, i32)>>;
fn visual(src: String, ratio: Signal<f32>, dimensions: Option<(usize, Dimensions)>) -> AnyElement {
    let display_src = signal(src.clone());
    let attempted = stored(false);
    let media = use_context::<crate::store::MediaStore>();
    let avif = nsh_core::access::file_url_path(&src).filter(|p| {
        p.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("avif"))
    });
    image(move || ImageSrc::from(display_src.get()))
        .on_load(
            move |size: &nsh_core::geometry::Size<nsh_core::geometry::DevicePixels>| {
                if size.width.0 > 0 && size.height.0 > 0 {
                    ratio.try_set(size.width.0 as f32 / size.height.0 as f32);
                    if let Some((index, dims)) = dimensions {
                        dims.try_set(Some((index, size.width.0, size.height.0)));
                    }
                }
            },
        )
        .on_error(move |_: &str| {
            if let (Some(media), Some(path)) = (media, avif.as_ref())
                && !attempted.with(|v| std::mem::replace(v, true))
            {
                media.decode_avif_fallback(path.clone(), move |url| {
                    display_src.try_set(url.clone());
                    measure(url, ratio);
                });
            }
        })
        .w_full()
        .aspect_ratio(ratio)
        .object_fit(ResizeMode::Contain)
        .into_element()
}
fn aspect(src: String) -> Signal<f32> {
    let ratio = signal(16. / 9.);
    measure(src, ratio);
    ratio
}
fn measure(src: String, ratio: Signal<f32>) {
    spawn(async move {
        if let Ok(s) = image_size(src).await
            && s.height.0 > 0
            && s.width.0 > 0
        {
            ratio.try_set(s.width.0 as f32 / s.height.0 as f32);
        }
    });
}

pub(super) fn picture(
    cx: RenderContext,
    img: &Image,
    link: Option<TextViewImageLink>,
) -> AnyElement {
    let info = md::LavaImage::parse(&img.src, &img.alt, img.title.clone());
    let Some(entry) = image_info(cx, &info) else {
        return text(format!("图片不可用 · {}", info.alt))
            .text_color(on_surface_variant)
            .into_element();
    };
    let ratio = aspect(entry.src.clone());
    let label = if info.alt.is_empty() {
        "放大查看".to_owned()
    } else {
        format!("查看图片 · {}", info.alt)
    };
    let picture = visual(entry.src.clone(), ratio, None);
    view()
        .w_full()
        .when(info.centered, |v| v.items_center())
        .child(
            row_button(label)
                .w_full()
                .when_some(info.width_px, |v, w| v.max_w(px(w)))
                .justify_center()
                .on_press(move || {
                    if let Some(l) = &link {
                        cx.ws.open_link(&l.url);
                        return;
                    }
                    let gallery = cx.images.get();
                    if let Some(index) = gallery
                        .iter()
                        .position(|i| i.src == entry.src && i.alt == entry.alt)
                    {
                        cx.ws.show_gallery(gallery, index);
                    }
                })
                .child(picture),
        )
        .into_element()
}

pub fn lightbox(ws: WorkspaceStore) -> AnyElement {
    when(
        move || ws.lightbox().is_some(),
        move || {
            let zoom = element_ref();
            let dimensions: Dimensions = signal(None);
            let step = move |delta: f32| {
                if let Some(state) = ws.lightbox() {
                    let scale = if delta == 0. {
                        1.
                    } else {
                        (state.zoom + delta).clamp(1., 5.)
                    };
                    ws.zoom(scale);
                    zoom.zoom_to(scale, None, !reduce_motion());
                }
            };
            on_key("left", move |_| ws.step_image(-1));
            on_key("right", move |_| ws.step_image(1));
            let current = computed(move || ws.lightbox().map(|s| (s.src, s.index)));
            let single = move || ws.lightbox().is_none_or(|s| s.total <= 1);
            let metadata = text(move || {
                ws.lightbox().map_or(String::new(), |s| {
                    format!(
                        "{}   {}{}{}",
                        s.alt,
                        s.format_label,
                        dimensions
                            .get()
                            .filter(|(i, _, _)| *i == s.index)
                            .map_or(String::new(), |(_, w, h)| format!(" · {w} × {h}")),
                        s.file_size_bytes
                            .map_or(String::new(), |n| format!(" · {}", file_size(n)))
                    )
                })
            });
            nsh_base::dialog()
                .label("图片查看器")
                .on_cancel(move || ws.close_lightbox())
                .child(
                    view()
                        .flex_1()
                        .p_safe_area()
                        .bg(|| scrim().opacity(0.88))
                        .text_color(on_surface)
                        .child(
                            nsh_base::title_bar()
                                .test_id("lightbox-bar")
                                .h(|| px(TITLE_BAR_HEIGHT.max(target_size().0)))
                                .bg(surface_container)
                                .child(
                                    view()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .h_full()
                                        .flex_row()
                                        .items_center()
                                        .gap_2()
                                        .px_2()
                                        .child(
                                            icon_action("返回", LavaIcon::Back, move || {
                                                ws.close_lightbox()
                                            })
                                            .test_id("lightbox-back")
                                            .flex_shrink(0.),
                                        )
                                        .child(metadata.flex_1().min_w(px(0.)).truncate())
                                        .child(
                                            icon_action(
                                                "关闭灯箱",
                                                LavaIcon::Close,
                                                move || ws.close_lightbox(),
                                            )
                                            .test_id("lightbox-close")
                                            .flex_shrink(0.),
                                        ),
                                ),
                        )
                        .child(dynamic(move || {
                            let (src, index) = current.get()?;
                            let ratio = aspect(src.clone());
                            Some(
                                scroll()
                                    .key(index.to_string())
                                    .element_ref(&zoom)
                                    .flex_1()
                                    .zoomable(true)
                                    .zoom_range(1., 5.)
                                    .center_content(true)
                                    .on_scroll(move |e: &ScrollEvent| ws.zoom(e.zoom_scale))
                                    .child(view().w(|| window().width).child(visual(
                                        src,
                                        ratio,
                                        Some((index, dimensions)),
                                    ))),
                            )
                        }))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_center()
                                .bg(surface_container_high)
                                .child(
                                    icon_action("上一张", LavaIcon::Back, move || {
                                        ws.step_image(-1)
                                    })
                                    .disabled(single),
                                )
                                .child(
                                    text(move || {
                                        ws.lightbox().map_or(String::new(), |s| {
                                            format!("{} / {}", s.index + 1, s.total)
                                        })
                                    })
                                    .tabular_nums(),
                                )
                                .child(
                                    icon_action("下一张", LavaIcon::Forward, move || {
                                        ws.step_image(1)
                                    })
                                    .disabled(single),
                                )
                                .child(icon_action("缩小", LavaIcon::ZoomOut, move || {
                                    step(-0.25)
                                }))
                                .child(
                                    text(move || {
                                        ws.lightbox().map_or(String::new(), |s| {
                                            format!("{:.0}%", s.zoom * 100.)
                                        })
                                    })
                                    .tabular_nums(),
                                )
                                .child(icon_action("放大", LavaIcon::ZoomIn, move || step(0.25)))
                                .child(icon_action("重置缩放", LavaIcon::Reset, move || {
                                    step(0.)
                                })),
                        ),
                )
        },
    )
    .into_element()
}

pub(super) fn player(cx: RenderContext, src: &str, title: &str, is_video: bool) -> AnyElement {
    let Some(file) = local(cx, src) else {
        return text(format!("媒体不可用 · {src}"))
            .text_color(on_surface_variant)
            .into_element();
    };
    let url = platform::file_url(&file);
    let error_message = signal(String::new());
    let control = if is_video {
        video(url)
            .controls(true)
            .paused(true)
            .w_full()
            .aspect_ratio(16. / 9.)
            .on_error(move |e: &str| error_message.set(format!("无法播放视频 · {e}")))
            .into_element()
    } else {
        audio(url, error_message)
    };
    view()
        .rounded_xl()
        .bg(surface_container_low)
        .p_3()
        .gap_2()
        .child(control)
        .child(when(
            move || !error_message.get().is_empty(),
            move || text(move || error_message.get()).text_color(error),
        ))
        .child(
            view()
                .flex_row()
                .items_center()
                .child(
                    text(if title.is_empty() { src } else { title }.to_owned())
                        .flex_1()
                        .truncate(),
                )
                .child(icon_action(
                    "使用外部播放器打开",
                    LavaIcon::Open,
                    move || {
                        drop(open_path(file.clone()));
                    },
                )),
        )
        .into_element()
}

fn audio(url: String, error: Signal<String>) -> AnyElement {
    let player = stored(audio_player(&url, PlayerSettings::default()));
    let playing = signal(false);
    let length = signal(0f64);
    let position = signal(0f64);
    let speed = signal(1usize);
    const SPEEDS: [f32; 5] = [0.75, 1., 1.25, 1.5, 2.];
    cleanup(move || {
        player.try_with(|p| p.close());
    });
    spawn(async move {
        // AudioPlayer is not Clone. Borrow only for a single poll so controls
        // can still seek and pause between events.
        while let Some(event) = std::future::poll_fn(|cx| {
            player
                .try_with(|p| p.poll_next(cx))
                .unwrap_or(std::task::Poll::Ready(None))
        })
        .await
        {
            match event {
                AudioEvent::Load { duration: Some(d) } => {
                    length.try_set(d.as_secs_f64());
                }
                AudioEvent::Playing => {
                    playing.try_set(true);
                }
                AudioEvent::Paused => {
                    playing.try_set(false);
                }
                AudioEvent::Ended => {
                    playing.try_set(false);
                    position.try_set(0.);
                }
                AudioEvent::Progress {
                    position: p,
                    duration,
                } => {
                    position.try_set(p.as_secs_f64());
                    if let Some(d) = duration {
                        length.try_set(d.as_secs_f64());
                    }
                }
                AudioEvent::Failed { message, .. } => {
                    playing.try_set(false);
                    error.try_set(format!("无法播放音频 · {message}"));
                }
                _ => {}
            }
        }
    });
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(dynamic(move || {
            let (label, icon) = if playing.get() {
                ("暂停", LavaIcon::Pause)
            } else {
                ("播放", LavaIcon::Play)
            };
            icon_action(label, icon, move || {
                player.with(|p| if playing.get() { p.pause() } else { p.play() })
            })
        }))
        .child(
            nsh_m3::slider()
                .flex_1()
                .accessibility_label("播放进度")
                .min(0.)
                .max(move || length.get().max(1.))
                .step(0.1)
                .value(move || Some(SliderValue::Single(position.get())))
                .disabled(move || length.get() == 0.)
                .on_change(move |v: &SliderValue| {
                    if let SliderValue::Single(s) = v {
                        player.with(|p| p.seek(Duration::from_secs_f64(*s)));
                        position.set(*s);
                    }
                }),
        )
        .child(
            text(move || {
                format!(
                    "{:02}:{:02}",
                    position.get() as u64 / 60,
                    position.get() as u64 % 60
                )
            })
            .tabular_nums()
            .text_sm(),
        )
        .child(
            row_button("播放速度")
                .justify_center()
                .on_press(move || {
                    speed.update(|i| *i = (*i + 1) % SPEEDS.len());
                    player.with(|p| {
                        let mut settings = p.settings();
                        settings.rate = SPEEDS[speed.get()];
                        p.set_settings(settings);
                    });
                })
                .child(text(move || format!("{}×", SPEEDS[speed.get()]))),
        )
        .into_element()
}
