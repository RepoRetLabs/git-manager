use super::*;
use crate::preview::media::PreviewKind;

#[test]
fn measure_drag_reports_image_pixels() {
    let span = measure_pixel_span(
        100.0,
        50.0,
        100.0,
        50.0,
        MediaLayout::Zoom,
        1.0,
        0.0,
        0.0,
        1.0,
        10.0,
        10.0,
        30.0,
        25.0,
    )
    .expect("span");
    assert_eq!(
        span.0,
        MeasuredPixels {
            width: 20,
            height: 15
        }
    );
    assert_eq!(span.1, (10.0, 10.0, 20.0, 15.0));
    assert!(measure_pixel_span(
        100.0,
        50.0,
        100.0,
        50.0,
        MediaLayout::Zoom,
        1.0,
        0.0,
        0.0,
        1.0,
        10.0,
        10.0,
        10.2,
        10.2,
    )
    .is_none());
    let doubled = measure_pixel_span(
        50.0,
        25.0,
        100.0,
        50.0,
        MediaLayout::Zoom,
        2.0,
        0.0,
        0.0,
        2.0,
        20.0,
        20.0,
        60.0,
        50.0,
    )
    .expect("logical pixels");
    assert_eq!(
        doubled.0,
        MeasuredPixels {
            width: 40,
            height: 30
        }
    );
}

#[test]
fn measure_handles_move_and_resize() {
    let rect = (10.0, 20.0, 40.0, 30.0);
    assert_eq!(
        measure_grip_at(rect, 10.0, 20.0, MEASURE_GRIP_PX),
        Some(MeasureGrip::NorthWest)
    );
    assert_eq!(
        measure_grip_at(rect, 50.0, 35.0, MEASURE_GRIP_PX),
        Some(MeasureGrip::East)
    );
    assert_eq!(
        measure_grip_at(rect, 25.0, 30.0, MEASURE_GRIP_PX),
        Some(MeasureGrip::Body)
    );
    assert_eq!(measure_grip_at(rect, 0.0, 0.0, MEASURE_GRIP_PX), None);
    assert_eq!(
        measure_translate(rect, 100.0, -40.0, 80.0, 60.0),
        (40.0, 0.0, 40.0, 30.0)
    );
    assert_eq!(
        measure_resize(rect, MeasureGrip::East, 70.0, 20.0, 80.0, 60.0),
        (10.0, 20.0, 60.0, 30.0)
    );
    assert_eq!(
        measure_rect_pixels((10.0, 20.0, 20.0, 15.0), 2.0),
        MeasuredPixels {
            width: 40,
            height: 30
        }
    );
}

#[test]
fn measure_margins_count_each_open_side() {
    assert_eq!(
        measure_margin_pixels((10.0, 4.0, 30.0, 20.0), 100.0, 50.0, 1.0),
        MeasureMargins {
            top: 4,
            right: 60,
            bottom: 26,
            left: 10,
        }
    );
    assert_eq!(
        measure_margin_pixels((10.0, 4.0, 20.0, 6.0), 100.0, 80.0, 2.0),
        MeasureMargins {
            top: 8,
            right: 140,
            bottom: 140,
            left: 20,
        }
    );
    let flush = measure_margin_pixels((0.0, 0.0, 100.0, 50.0), 100.0, 50.0, 1.0);
    assert_eq!(flush.top, 0);
    assert_eq!(flush.right, 0);
    assert_eq!(flush.bottom, 0);
    assert_eq!(flush.left, 0);
}

#[test]
fn measure_gap_chips_sit_in_the_open_margin() {
    let image = (0.0, 0.0, 200.0, 100.0);
    let selection = (20.0, 10.0, 80.0, 40.0);
    let chip = Some((10.0, 8.0));
    let places = measure_gap_places(image, selection, chip, chip, chip, chip);
    assert_eq!(places.top, Some((55.0, 1.0)));
    assert_eq!(places.left, Some((5.0, 26.0)));
    assert_eq!(places.right, Some((145.0, 26.0)));
    assert_eq!(places.bottom, Some((55.0, 71.0)));
    let flush = measure_gap_places(image, (0.0, 0.0, 80.0, 40.0), chip, chip, chip, None);
    assert_eq!(flush.top, None);
    assert_eq!(flush.left, None);
    assert_eq!(flush.right, Some((135.0, 16.0)));
    assert_eq!(flush.bottom, Some((35.0, 66.0)));
    let tight = measure_gap_places(
        (10.0, 10.0, 100.0, 80.0),
        (12.0, 14.0, 40.0, 30.0),
        Some((20.0, 16.0)),
        None,
        None,
        Some((20.0, 16.0)),
    );
    assert_eq!(tight.top, Some((22.0, 10.0)));
    assert_eq!(tight.left, Some((10.0, 21.0)));
}

#[test]
fn measure_labels_stay_inside_the_rectangle() {
    let places = measure_label_places((50.0, 4.0, 40.0, 30.0), (20.0, 10.0), (12.0, 16.0));
    assert_eq!(places.width_side, MeasureLabelSide::Top);
    assert_eq!(places.width_at, (60.0, 10.0));
    assert_eq!(places.height_side, MeasureLabelSide::Left);
    assert_eq!(places.height_at, (56.0, 11.0));
    let tight = measure_label_places((0.0, 0.0, 10.0, 8.0), (20.0, 10.0), (16.0, 12.0));
    assert_eq!(tight.width_at, (0.0, 0.0));
    assert_eq!(tight.height_at, (0.0, 0.0));
    assert!(tight.width_at.0 >= 0.0 && tight.width_at.1 >= 0.0);
    assert!(tight.height_at.0 >= 0.0 && tight.height_at.1 >= 0.0);
}

#[test]
fn measure_rect_snaps_to_whole_pixels() {
    assert_eq!(
        snap_measure_rect((10.4, 2.6, 20.2, 8.8), 100.0, 80.0),
        (10.0, 3.0, 20.0, 9.0)
    );
    assert_eq!(
        snap_measure_rect((90.6, 70.4, 20.0, 20.0), 100.0, 80.0),
        (80.0, 60.0, 20.0, 20.0)
    );
}

#[test]
fn layout_dust_does_not_ceil_past_the_view() {
    assert_eq!(snap_layout_px(480.000_000_000_000_06), 480.0);
    assert!((snap_layout_px(480.2) - 480.2).abs() < 1e-9);
    assert_eq!(snap_layout_px(0.0), 1.0);
}

#[test]
fn t1_zoom_clamps_and_steps() {
    assert_eq!(clamp_zoom(1.0), 1.0);
    assert_eq!(clamp_zoom(0.0), ZOOM_MIN);
    assert_eq!(clamp_zoom(f64::NAN), 1.0);
    assert_eq!(clamp_zoom(100.0), ZOOM_MAX);
    assert!((zoom_in(1.0) - ZOOM_STEP).abs() < 1e-9);
    assert!((zoom_out(ZOOM_STEP) - 1.0).abs() < 1e-9);
    assert_eq!(zoom_out(ZOOM_MIN), ZOOM_MIN);
    assert_eq!(zoom_in(ZOOM_MAX), ZOOM_MAX);
}

#[test]
fn zoom_ladder_steps_within_half_a_percent() {
    assert_eq!(ladder_step(57.0, 1), Some(75));
    assert_eq!(ladder_step(57.0, -1), Some(50));
    assert_eq!(ladder_step(100.2, 1), Some(125));
    assert_eq!(ladder_step(200.0, 1), Some(250));
    assert_eq!(ladder_step(600.0, 1), Some(800));
    assert_eq!(ladder_step(800.0, 1), None);
    assert_eq!(ladder_step(25.0, -1), None);
    assert_eq!(ladder_step(812.0, -1), Some(800));
    assert_eq!(ladder_step(812.0, 1), None);
    assert_eq!(ladder_step(100.0, 0), None);
    assert!(at_ladder_limit(25.0, -1, 1.0));
    assert!(at_ladder_limit(800.0, 1, 1.0));
    assert!(!at_ladder_limit(800.0, -1, 1.0));
    assert!(!at_ladder_limit(25.0, 1, 1.0));
    assert!(!at_ladder_limit(100.0, 1, 1.0));
    assert!(!at_ladder_limit(100.0, -1, 1.0));
    assert!(
        at_ladder_limit(400.0, 1, 2.0),
        "500% of a 2× raster is past 800%"
    );
    assert!(!at_ladder_limit(300.0, 1, 2.0));
    assert!(
        at_ladder_limit(50.0, -1, 0.4),
        "25% of a 0.4 factor falls under the minimum zoom"
    );
    for preset in ZOOM_MENU_PRESETS {
        assert!(
            ZOOM_LADDER.contains(&preset),
            "{preset} is not on the ladder"
        );
    }
    assert!((image_zoom_for_percent(500.0, 2.0) - ZOOM_MAX).abs() < 1e-9);
    assert!((image_zoom_for_percent(25.0, 1.0) - ZOOM_MIN).abs() < 1e-9);
    let actual = pdf_zoom_for_percent(96.0, 72.0, 1.0, 100.0);
    let from_pdf = pdf_zoom_for_percent(96.0, 72.0, 1.0, 150.0);
    assert!((image_zoom_for_percent(150.0, actual) - from_pdf).abs() < 1e-9);
}

#[test]
fn t2_page_index_and_chrome() {
    assert_eq!(clamp_page(0, 0), 0);
    assert_eq!(clamp_page(9, 3), 2);
    assert!(!page_can_prev(0));
    assert!(page_can_prev(1));
    assert!(!page_can_next(0, 1));
    assert!(page_can_next(0, 2));
    assert!(!page_can_next(1, 2));
    assert_eq!(prev_page(0), 0);
    assert_eq!(prev_page(2), 1);
    assert_eq!(next_page(0, 3), 1);
    assert_eq!(next_page(2, 3), 2);
    assert!(!pdf_chrome_visible(PreviewKind::Raster, 8));
    assert!(!pdf_chrome_visible(PreviewKind::Pdf, 1));
    assert!(pdf_chrome_visible(PreviewKind::Pdf, 2));
    assert_eq!(page_label(0, 4), "1 / 4");
    assert_eq!(page_label(0, 0), "0 / 0");
}

#[test]
fn pixel_grid_is_whole_device_pixels() {
    assert!(texture_scale_is_pixel_grid(1.0, 1), "100% on a 1× screen");
    assert!(texture_scale_is_pixel_grid(1.0, 2), "100% on a 2× screen");
    assert!(texture_scale_is_pixel_grid(2.0, 2), "200% on a 2× screen");
    assert!(texture_scale_is_pixel_grid(1.5, 2), "150% on a 2× screen");
    assert!(
        !texture_scale_is_pixel_grid(1.25, 2),
        "125% on a 2× screen is 2.5 device pixels"
    );
    assert!(
        !texture_scale_is_pixel_grid(0.73, 2),
        "a fractional fit stays smooth"
    );
    assert!(!texture_scale_is_pixel_grid(1.0, 0));
    assert!(!texture_scale_is_pixel_grid(0.0, 2));
    assert!(!texture_scale_is_pixel_grid(f64::NAN, 2));
    assert_eq!(snap_device_origin(10.4, 20.6, 2), (10.5, 20.5));
    assert_eq!(snap_device_origin(10.0, 20.0, 2), (10.0, 20.0));
    assert_eq!(snap_device_origin(1.2, 3.8, 1), (1.0, 4.0));
}

#[test]
fn t3b_zoom_percent_rounds_and_never_shows_zero() {
    use crate::preview::media::svg_raster_factor;
    use crate::preview::svg_raster::raster_factor;

    assert_eq!(zoom_percent(1.0, 1.0), 100);
    assert_eq!(zoom_percent(0.374, 1.0), 37);
    assert_eq!(zoom_percent(0.005, 1.0), 1);
    assert_eq!(zoom_percent(0.0, 1.0), 1);
    assert_eq!(zoom_percent(f64::NAN, 1.0), 1);
    assert_eq!(zoom_percent(1.0, f64::NAN), 100);
    let factor = svg_raster_factor(8192, 4096);
    assert!((factor - 2.0).abs() < 1e-9);
    assert_eq!(zoom_percent(2.0, factor), 100);
    assert_eq!(zoom_percent(1.0, factor), 50);
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="8192" height="4096"><rect width="8192" height="4096"/></svg>"#;
    let from_bytes = raster_factor(svg);
    assert!((from_bytes - 2.0).abs() < 1e-6);
    assert_eq!(zoom_percent(2.0, from_bytes), 100);
    assert_eq!(zoom_percent(400.0 / 400.0, 1.0), 100);
    assert_eq!(zoom_percent(96.0 / 400.0, 1.0), 24);
}

#[test]
fn t3_fit_fill_scales() {
    assert!((contain_scale(200.0, 100.0, 100.0, 100.0) - 0.5).abs() < 1e-9);
    assert!((contain_scale(100.0, 200.0, 100.0, 100.0) - 0.5).abs() < 1e-9);
    assert!((cover_scale(200.0, 100.0, 100.0, 100.0) - 1.0).abs() < 1e-9);
    assert_eq!(fit_displayed_scale(50.0, 50.0, 200.0, 200.0), 1.0);
    assert!((fit_displayed_scale(400.0, 200.0, 200.0, 200.0) - 0.5).abs() < 1e-9);
    assert_eq!(contain_scale(0.0, 10.0, 10.0, 10.0), 1.0);
    assert_eq!(zoom_request(100.0, 50.0, 2.0), (200, 100));
}

#[test]
fn t4_zoom_in_out_from_fit() {
    let (layout, z) = zoom_in_from(MediaLayout::Fit, 1.0, 0.5, 1.0);
    assert_eq!(layout, MediaLayout::Zoom);
    assert!((z - 0.5 * ZOOM_STEP).abs() < 1e-9);
    let (layout, _) = zoom_out_from(MediaLayout::Zoom, 0.5 * ZOOM_STEP, 0.5);
    assert_eq!(layout, MediaLayout::Fit);
    let (layout, z) = zoom_out_from(MediaLayout::Zoom, 2.0, 0.5);
    assert_eq!(layout, MediaLayout::Zoom);
    assert!(z > 1.0);
}

#[test]
fn t5_pinch_and_stack_scroll() {
    assert!((pinch_apply(1.0, 2.0) - 2.0).abs() < 1e-9);
    assert_eq!(pinch_apply(1.0, 0.0), 1.0);
    assert_eq!(pinch_apply(1.0, f64::NAN), 1.0);
    assert_eq!(pinch_apply(8.0, 2.0), ZOOM_MAX);
    assert_eq!(stack_fit_scale(200.0, 100.0), 0.5);
    assert_eq!(stack_fit_scale(50.0, 100.0), 2.0);
    assert_eq!(stack_fill_scale(50.0, 100.0), 2.0);
    assert!((pdf_actual_px(72.0, 1.0) - 96.0).abs() < 1e-9);
    assert!((pdf_actual_px(72.0, 2.0) - 96.0).abs() < 1e-9);
    assert!((pdf_zoom_for_percent(96.0, 72.0, 1.0, 100.0) - 1.0).abs() < 1e-9);
    assert!((pdf_zoom_for_percent(96.0, 72.0, 2.0, 100.0) - 1.0).abs() < 1e-9);
    assert_eq!(
        PdfAutomaticChoice::from_token("100"),
        PdfAutomaticChoice::Percent(100)
    );
    assert_eq!(PdfAutomaticChoice::from_token("nope").token(), "100");
    assert_eq!(PdfAutomaticChoice::from_token("").token(), "100");
    let wide = pdf_automatic_zoom(
        120.0,
        480.0,
        90.0,
        360.0,
        800.0,
        600.0,
        1.0,
        PdfAutomaticChoice::Percent(100),
    );
    assert!(
        (wide - 1.0).abs() < 1e-9,
        "portrait in a wide view stays at 100%, got {wide}"
    );
    assert!(
        (wide - 1.25).abs() > 0.01,
        "portrait in a wide view is not 125%, got {wide}"
    );
    let narrow = pdf_automatic_zoom(
        120.0,
        480.0,
        90.0,
        360.0,
        100.0,
        400.0,
        1.0,
        PdfAutomaticChoice::Percent(100),
    );
    assert!(
        (narrow - 100.0 / 120.0).abs() < 1e-9,
        "portrait in a narrow view uses the width, got {narrow}"
    );
    assert!(
        narrow < 1.0,
        "portrait in a narrow view stays under 100%, got {narrow}"
    );
    let landscape = pdf_automatic_zoom(
        480.0,
        120.0,
        360.0,
        90.0,
        200.0,
        200.0,
        1.0,
        PdfAutomaticChoice::Percent(100),
    );
    assert!((landscape - contain_scale(480.0, 120.0, 200.0, 200.0)).abs() < 1e-9);
    let hidpi = pdf_automatic_zoom(
        120.0,
        480.0,
        90.0,
        360.0,
        800.0,
        600.0,
        2.0,
        PdfAutomaticChoice::Percent(100),
    );
    assert!(
        (hidpi - 1.0).abs() < 1e-9,
        "HiDPI Automatic stays at 100%, got {hidpi}"
    );
    let cap_200 = pdf_automatic_zoom(
        120.0,
        480.0,
        90.0,
        360.0,
        800.0,
        600.0,
        1.0,
        PdfAutomaticChoice::Percent(200),
    );
    assert!(
        (cap_200 - 2.0).abs() < 1e-9,
        "200% cap in a wide view is 200% of actual size, got {cap_200}"
    );
    let uncapped = pdf_automatic_zoom(
        120.0,
        480.0,
        90.0,
        360.0,
        800.0,
        600.0,
        1.0,
        PdfAutomaticChoice::FitWidth,
    );
    assert!(
        (uncapped - stack_fit_scale(120.0, 800.0)).abs() < 1e-9,
        "fit width has no cap, got {uncapped}"
    );
    let page = pdf_automatic_zoom(
        120.0,
        480.0,
        90.0,
        360.0,
        800.0,
        600.0,
        1.0,
        PdfAutomaticChoice::FitPage,
    );
    assert!(
        (page - contain_scale(120.0, 480.0, 800.0, 600.0)).abs() < 1e-9,
        "fit page contains a portrait page, got {page}"
    );
    let wide_land = pdf_automatic_zoom(
        200.0,
        100.0,
        200.0,
        100.0,
        400.0,
        150.0,
        1.0,
        PdfAutomaticChoice::FitWidth,
    );
    assert!(
        (wide_land - contain_scale(200.0, 100.0, 400.0, 150.0)).abs() < 1e-9,
        "a landscape page still fits the page, got {wide_land}"
    );
    for token in ["fit-width", "fit-page", "100", "125", "150", "200"] {
        assert_eq!(PdfAutomaticChoice::from_token(token).token(), token);
    }
    assert_eq!(lazy_range(0, 10, 2), (0, 3));
    assert_eq!(lazy_range(5, 10, 2), (3, 8));
    assert_eq!(lazy_range(9, 10, 2), (7, 10));
    assert_eq!(lazy_range(0, 0, 2), (0, 0));
    let heights = [100.0, 100.0, 100.0];
    assert_eq!(offset_for_page(0, &heights, 10.0), 0.0);
    assert_eq!(offset_for_page(1, &heights, 10.0), 110.0);
    assert_eq!(offset_for_page(2, &heights, 10.0), 220.0);
    assert_eq!(page_at_center(0.0, 100.0, &heights, 10.0), 0);
    assert_eq!(page_at_center(110.0, 100.0, &heights, 10.0), 1);
    assert_eq!(page_at_center(250.0, 80.0, &heights, 10.0), 2);
    assert_eq!(preserve_scroll(50.0, 200.0, 100.0, 400.0, 100.0), 150.0);
    assert_eq!(preserve_scroll(0.0, 100.0, 100.0, 400.0, 100.0), 0.0);
    assert_eq!(zoom_focus_scroll(80.0, 30.0, 2.0), 130.0);
    assert_eq!(zoom_focus_scroll(80.0, 30.0, 0.5), 10.0);
    let heights = [100.0, 100.0];
    assert_eq!(remap_stack_pos(40.0, &heights, 10.0, 2.0), 80.0);
    assert_eq!(remap_stack_pos(105.0, &heights, 10.0, 2.0), 205.0);
    assert_eq!(remap_stack_pos(120.0, &heights, 10.0, 2.0), 230.0);
    assert_eq!(clamp_scroll(-10.0, 500.0, 100.0), 0.0);
    assert_eq!(clamp_scroll(50.0, 200.0, 100.0), 50.0);
    assert_eq!(clamp_scroll(999.0, 200.0, 100.0), 100.0);
}

#[test]
fn pdf_render_steps_and_visible_pages_come_first() {
    let (step, mult) = pdf_render_level(1.0, 1.0);
    assert_eq!(step, 0);
    assert!((mult - 1.0).abs() < 1e-9);
    let (step, mult) = pdf_render_level(2.0, 1.0);
    assert!(mult + 1e-9 >= 2.0, "200% renders at least 2x, got {mult}");
    assert!((pdf_px_per_pt(2.0, 1.0) - mult * 96.0 / 72.0).abs() < 1e-9);
    assert_eq!(pdf_render_step(2.0, 1.0), step);
    let (down, low) = pdf_render_level(0.5, 1.0);
    assert!(
        low + 1e-9 >= 0.5,
        "50% stays at least 0.5, got {low} (step {down})"
    );
    let px = pdf_px_per_pt(8.0, 1.0);
    let (w, h) = crate::preview::pdf::pdf_raster_pixels(5000.0, 8000.0, px).expect("capped pixels");
    assert!(w <= 8192 && h <= 8192, "800% edges {w}x{h}");
    assert!(w == 8192 || h == 8192, "800% uses the cap, got {w}x{h}");
    let heights = [100.0, 100.0, 100.0, 100.0];
    assert_eq!(pdf_sharp_pages(220.0, 100.0, &heights, 10.0), vec![2, 1, 3]);
    assert_eq!(
        pdf_sharp_pages(0.0, 250.0, &heights, 10.0),
        vec![0, 1, 2, 3]
    );
    assert_eq!(pdf_sharp_pages(0.0, 50.0, &heights, 10.0), vec![0, 1]);
}

#[test]
fn tile_rect_snaps_clips_and_stays_within_8192() {
    let grid = PDF_TILE_GRID;
    let margin = PDF_TILE_MARGIN;
    let cases = [
        ((0.0, 0.0, 400.0, 300.0), (5000.0, 8000.0), (0, 0, 512, 512)),
        (
            (1000.0, 2000.0, 400.0, 300.0),
            (5000.0, 8000.0),
            (512, 1536, 1024, 1024),
        ),
        (
            (1040.0, 2040.0, 400.0, 300.0),
            (5000.0, 8000.0),
            (512, 1536, 1536, 1024),
        ),
        ((0.0, 0.0, 100.0, 80.0), (300.0, 200.0), (0, 0, 300, 200)),
        (
            (0.0, 0.0, 10000.0, 50.0),
            (30000.0, 1000.0),
            (512, 0, 8192, 512),
        ),
        (
            (1800.0, 2000.0, 400.0, 300.0),
            (5000.0, 8000.0),
            (1536, 1536, 1024, 1024),
        ),
    ];
    for (view, page, expect) in cases {
        let got = tile_rect(view, page, grid, margin);
        assert_eq!(
            (got.0, got.1, i32::from(got.2), i32::from(got.3)),
            expect,
            "view {view:?} page {page:?}"
        );
        assert!(got.2 <= 8192 && got.3 <= 8192);
        assert!(got.0 >= 0 && got.1 >= 0);
        assert!(f64::from(got.0) + f64::from(got.2) <= page.0 + 1.0);
        assert!(f64::from(got.1) + f64::from(got.3) <= page.1 + 1.0);
    }
    let first = tile_rect(
        (1000.0, 2000.0, 400.0, 300.0),
        (5000.0, 8000.0),
        grid,
        margin,
    );
    let inside = (1040.0, 2040.0, 400.0, 300.0);
    assert!(tile_covers_view(inside, first));
    let outside = (1800.0, 2000.0, 400.0, 300.0);
    assert!(!tile_covers_view(outside, first));
}

#[test]
fn t6_zoom_about_cursor_and_wheel() {
    assert_eq!(zoom_about(40.0, 30.0, 1.0, 2.0), 110.0);
    assert_eq!(zoom_about(40.0, 30.0, 2.0, 1.0), 5.0);
    assert!((zoom_about(0.0, 50.0, 1.0, 1.0) - 0.0).abs() < 1e-9);
    assert_eq!(content_height(100.0, 1, 2.0, 10.0), 200.0);
    assert_eq!(content_height(100.0, 3, 2.0, 10.0), 640.0);
    let m = wheel_zoom_multiplier(-1.0, false);
    assert!((m - 1.2).abs() < 1e-9);
    let p = wheel_zoom_multiplier(10.0, true);
    assert!(p < 1.0 && p > 0.9);
    assert_eq!(pinch_apply_clamped(1.0, 0.1, 0.5), 0.5);
    assert!(pinch_apply_clamped(0.5, 2.0, 0.5) > 0.9);
}

#[test]
fn t7_padded_fit_zoom_keeps_cursor() {
    assert_eq!(axis_pad(100.0, 80.0), 10.0);
    assert_eq!(axis_pad(100.0, 120.0), 0.0);
    assert_eq!(zoom_scroll_padded(10.0, 20.0, 5.0, 1.0, 1.0, 5.0), 10.0);
    // Landscape contained in 100×100: 100×50, pad_y=25. Zoom 2× about center.
    let y = zoom_scroll_padded(0.0, 50.0, 25.0, 0.5, 1.0, 0.0);
    assert!((y - 0.0).abs() < 1e-9);
    // Same, about a point 10px down from the image top (viewport y=35).
    let y = zoom_scroll_padded(0.0, 35.0, 25.0, 0.5, 1.0, 0.0);
    assert!((y - (-15.0)).abs() < 1e-9);
    assert_eq!(clamp_scroll(y, 100.0, 100.0), 0.0);
    let x = zoom_scroll_padded(0.0, 20.0, 0.0, 0.5, 1.0, 0.0);
    assert!((x - 20.0).abs() < 1e-9);
    // Portrait 100-wide in 200 view: pad_x=50. First pinch frame about center.
    let pad1 = axis_pad(200.0, 101.0);
    let x = zoom_scroll_padded(0.0, 100.0, 50.0, 0.5, 0.505, pad1);
    assert!((x - 0.0).abs() < 1e-9);
    // 2× about the image center: still centered, not left-origin.
    let x = zoom_scroll_padded(0.0, 100.0, 50.0, 1.0, 2.0, 0.0);
    assert!((x - 0.0).abs() < 1e-9);
}

#[test]
fn t8_image_dest_centered_and_pinch_does_not_jump_left() {
    // Portrait contained in a square: must be centered, not top-left.
    let (x, y, w, h) = image_dest_rect(100.0, 200.0, 200.0, 200.0, MediaLayout::Fit, 1.0, 9.0, 9.0);
    assert!((x - 50.0).abs() < 1e-9);
    assert!((y - 0.0).abs() < 1e-9);
    assert!((w - 100.0).abs() < 1e-9);
    assert!((h - 200.0).abs() < 1e-9);
    // Landscape: vertical letterbox.
    let (x, y, w, h) = image_dest_rect(200.0, 100.0, 200.0, 200.0, MediaLayout::Fit, 1.0, 0.0, 0.0);
    assert!((x - 0.0).abs() < 1e-9);
    assert!((y - 50.0).abs() < 1e-9);
    assert!((w - 200.0).abs() < 1e-9);
    assert!((h - 100.0).abs() < 1e-9);
    // First pinch frame from Fit: dest still smaller than the pane → pan stays 0.
    let pan = image_zoom_pan(100.0, 200.0, 1.0, 1.01, 0.0, 100.0);
    assert!((pan - 0.0).abs() < 1e-9);
    let (x, _, w, _) = image_dest_rect(
        100.0,
        200.0,
        200.0,
        200.0,
        MediaLayout::Zoom,
        1.01,
        pan,
        0.0,
    );
    assert!((w - 101.0).abs() < 1e-9);
    assert!((x - axis_pad(200.0, 101.0)).abs() < 1e-9);
    // Past the pane: 3× about center keeps the image center under the cursor.
    let pan = image_zoom_pan(100.0, 200.0, 1.0, 3.0, 0.0, 100.0);
    assert!((pan - 50.0).abs() < 1e-9);
    let (x, _, w, _) =
        image_dest_rect(100.0, 200.0, 200.0, 200.0, MediaLayout::Zoom, 3.0, pan, 0.0);
    assert!((w - 300.0).abs() < 1e-9);
    assert!((x - (-50.0)).abs() < 1e-9);
    assert!((image_center_pan(200.0, 100.0, 1.0) - 50.0).abs() < 1e-9);
}

#[test]
fn t9_image_drag_and_kinetic_coast() {
    assert_eq!(image_drag_pan(40.0, 10.0, 100.0), 30.0);
    assert_eq!(image_drag_pan(5.0, 20.0, 100.0), 0.0);
    assert_eq!(image_drag_pan(90.0, -20.0, 100.0), 100.0);
    let (pan, vel, moving) = kinetic_step(0.0, 0.1, 0.016, 1000.0);
    assert!((pan - 1.6).abs() < 1e-9);
    assert!(vel > 0.0 && vel < 0.1);
    assert!(moving);
    let (pan, vel, moving) = kinetic_step(999.0, 1.0, 0.016, 1000.0);
    assert_eq!(pan, 1000.0);
    assert_eq!(vel, 0.0);
    assert!(!moving);
    let (_, _, moving) = kinetic_step(50.0, 0.001, 0.016, 1000.0);
    assert!(!moving);
    assert_eq!(kinetic_clamp_vel(9.0), KINETIC_MAX_PX_MS);
    // GTK decelerate 500 is px/s, not 500 px/ms (that would hit the edge in one frame).
    let v = kinetic_from_gtk_decelerate(500.0);
    assert!((v - 0.5).abs() < 1e-9);
    let (pan, _, moving) = kinetic_step(100.0, v, 0.016, 1000.0);
    assert!((pan - 108.0).abs() < 1e-6);
    assert!(moving);
    let (pan, vel, moving) = kinetic_step(100.0, 500.0, 0.016, 1000.0);
    assert!(pan < 200.0);
    assert!(vel.abs() <= KINETIC_MAX_PX_MS);
    assert!(moving);
}
