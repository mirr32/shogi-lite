//! shogi-lite: Claude とチャットで相談しながら指すための将棋盤
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod gui;

#[cfg(windows)]
fn main() {
    gui::run();
}

#[cfg(not(windows))]
fn main() {
    // Windows 以外では画面を出さず、初期局面を表示するだけ
    println!("shogi-lite の画面は Windows 専用です。\n");
    print!("{}", shogi::Position::startpos().to_bod());
}
