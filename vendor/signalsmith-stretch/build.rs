fn main() {
    println!("cargo:rerun-if-changed=src/wrapper.cpp");
    println!("cargo:rerun-if-changed=src/wrapper.h");
    println!("cargo:rerun-if-changed=signalsmith-stretch");
    println!("cargo:rerun-if-changed=signalsmith-linear");
    cc::Build::new()
        .file("src/wrapper.cpp")
        .include("signalsmith-stretch")
        .include(".")
        .cpp(true)
        .std("c++14")
        .warnings(false)
        .compile("signalsmith-stretch");
}
