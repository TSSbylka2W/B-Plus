mod arena;
#[cfg(windows)]
mod win_api;
#[cfg(windows)]
mod win_bsp;
#[cfg(windows)]
mod win_decl;
#[cfg(windows)]
mod win_file;
#[cfg(windows)]
pub use win_api::*;
#[cfg(windows)]
pub use win_bsp::bsp_run;
#[cfg(windows)]
pub use win_decl::Handle;
#[cfg(windows)]
pub use win_file::{
    file_close, file_exists, file_open, file_read, file_remove, file_size, file_write, read_file,
    write_file,
};

#[cfg(unix)]
mod unix;
#[cfg(unix)]
mod unix_bsp;
#[cfg(unix)]
mod unix_file;
#[cfg(unix)]
pub use unix::*;
#[cfg(unix)]
pub use unix_bsp::bsp_run;
#[cfg(unix)]
pub use unix_file::{
    file_close, file_exists, file_open, file_read, file_remove, file_size, file_write, read_file,
    write_file,
};
