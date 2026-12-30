    use super::neuro_command;
    use crate::args::Command;

    #[test]
    fn parses_train_steps_and_agent_flags() {
        let train = neuro_command(
            &mut ["train".to_owned(), "--steps".to_owned(), "10".to_owned()].into_iter(),
        );
        assert_eq!(train, Ok(Command::NeuroTrain { steps: 10 }));
        let agent = neuro_command(
            &mut [
                "agent".to_owned(),
                "--std".to_owned(),
                "--limit=8".to_owned(),
                "--apply".to_owned(),
            ]
            .into_iter(),
        );
        assert_eq!(
            agent,
            Ok(Command::NeuroAgent {
                std_only: true,
                limit: 8,
                apply: true,
            })
        );
        let fix = neuro_command(
            &mut ["fix".to_owned(), "std/a.bplus".to_owned(), "-w".to_owned()].into_iter(),
        );
        assert_eq!(
            fix,
            Ok(Command::NeuroFix {
                path: "std/a.bplus".to_owned(),
                write: true,
            })
        );
        assert!(neuro_command(&mut std::iter::once("agent".to_owned())).is_err());
    }

    #[test]
    fn parses_task_and_ask_options() {
        let task = neuro_command(
            &mut [
                "agent".to_owned(),
                "--task".to_owned(),
                "blueprint.json".to_owned(),
                "--batch".to_owned(),
                "128".to_owned(),
                "--iterations=4".to_owned(),
                "--cargo".to_owned(),
            ]
            .into_iter(),
        );
        assert_eq!(
            task,
            Ok(Command::NeuroTaskAgent {
                task: "blueprint.json".to_owned(),
                batch: Some(128),
                iterations: Some(4),
                cargo_check: true,
            })
        );
        let ask = neuro_command(
            &mut [
                "ask".to_owned(),
                "--brain=brain.bin".to_owned(),
                "--max-new".to_owned(),
                "4".to_owned(),
                "hello".to_owned(),
                "world".to_owned(),
            ]
            .into_iter(),
        );
        assert_eq!(
            ask,
            Ok(Command::NeuroAsk {
                query: "hello world".to_owned(),
                brain: Some("brain.bin".to_owned()),
                root: None,
                max_new: 4,
            })
        );
    }

    #[test]
    fn parses_serve_idle_timeout_and_defaults() {
        let default = neuro_command(&mut std::iter::once("serve".to_owned()));
        assert_eq!(
            default,
            Ok(Command::NeuroServe {
                host: "127.0.0.1".to_owned(),
                port: 8787,
                brain: None,
                root: None,
                max_new: 64,
                idle_timeout: 3600,
            })
        );
        let custom = neuro_command(
            &mut [
                "serve".to_owned(),
                "--port".to_owned(),
                "8790".to_owned(),
                "--idle-timeout".to_owned(),
                "90".to_owned(),
            ]
            .into_iter(),
        );
        assert!(matches!(
            custom,
            Ok(Command::NeuroServe {
                port: 8790,
                idle_timeout: 90,
                ..
            })
        ));
    }
