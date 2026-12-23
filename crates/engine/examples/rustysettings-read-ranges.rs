use rs_engine::{item, value};
fn main() {
    unsafe { windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED).ok() };
    let a: Vec<String> = std::env::args().collect();
    let i = item::open(&a[1], &a[2]).unwrap();
    let r = if a[3] == "v" { i.value(&a[4]) } else { i.property(&a[4]) };
    println!("{} {} {} = {:?}", a[2], a[3], a[4], r.map(|v| v.map(|v| value::read(&v, 1))));
}
