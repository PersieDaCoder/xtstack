use xtstack_ui::theme;

#[test]
fn every_family_registers() {
    for bytes in theme::FONTS {
        println!("{:?}", rune::text::add_static_font(bytes));
    }
    theme::register_fonts().unwrap();
}
