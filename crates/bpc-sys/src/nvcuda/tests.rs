    use super::NvCuda;

    #[test]
    fn load_or_report_unavailable() {
        match NvCuda::load() {
            Ok(cuda) => match cuda.first_device() {
                Ok(info) => assert_ne!(info.name, ""),
                Err(error) => assert_eq!(error.operation(), "cuDeviceGetCount"),
            },
            Err(error) => assert_eq!(error.operation(), "nvcuda_load"),
        }
    }
