//! O encoder na placa de vídeo integrada da Intel: `cl` fala com o driver; os kernels e a ordem deles estão em `zip.cl` e `zip.rs`.
#![allow(unsafe_code)]
pub mod cl;
