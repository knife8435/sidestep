use super::*;
use std::{
    fs,
    io::{Read, Write},
    net::TcpStream,
    process, thread,
    time::Duration,
};

#[test]
fn quit_releases_listener_and_exits_with_workers_busy() {
    const CHILD: &str = "SIDESTEP_TEST_EXIT_PROFILE";
    const NAME: &str = "app::exit_tests::quit_releases_listener_and_exits_with_workers_busy";
    if let Some(root) = env::var_os(CHILD) {
        let root = PathBuf::from(root);
        assert!(root.starts_with(env::temp_dir()));
        let _ole = native::Apartment::start().unwrap();
        let mut app = App::new(root.clone()).unwrap();
        assert!(app.bind(0));
        let port = app.feed.as_ref().unwrap().port;

        let (started, ready) = mpsc::channel();
        app.download_pet(move || {
            started.send(()).unwrap();
            thread::sleep(Duration::from_secs(30));
            Err("Mock download timed out")
        });
        ready.recv_timeout(Duration::from_secs(3)).unwrap();

        // Wait for the server to accept the headers, then withhold the body.
        let mut socket = TcpStream::connect(("127.0.0.1", port)).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        write!(
            socket,
            "POST /state HTTP/1.1\r\nHost: localhost:{port}\r\nContent-Type: application/json\r\n\
             Content-Length: 32\r\nExpect: 100-continue\r\n\r\n"
        )
        .unwrap();
        let mut reply = [0; 25];
        socket.read_exact(&mut reply).unwrap();
        assert_eq!(&reply, b"HTTP/1.1 100 Continue\r\n\r\n");
        fs::write(root.join("port"), port.to_string()).unwrap();
        app.command(Command::Quit, POINT::default());
        assert!(app.exiting && app.feed.is_none() && app.interval == 0);
        app.run().unwrap();
        return;
    }

    let root = crate::test_directory("app-exit");
    fs::write(
        root.join("preferences.json"),
        br#"{"AutoUpdate":false,"UpdateUrl":""}"#,
    )
    .unwrap();
    let mut child = process::Command::new(env::current_exe().unwrap())
        .args(["--exact", NAME])
        .env(CHILD, &root)
        .spawn()
        .unwrap();
    // Allow extra time for cold process startup, then bound the actual quit.
    let marker = root.join("port");
    let mut deadline = Instant::now() + Duration::from_secs(15);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if marker.exists() {
            deadline = deadline.min(Instant::now() + Duration::from_secs(3));
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_dir_all(&root);
            panic!("Child failed to exit with busy workers");
        }
        thread::sleep(Duration::from_millis(20));
    };
    let port = fs::read_to_string(marker);
    fs::remove_dir_all(root).unwrap();
    assert!(status.success(), "Child failed with {status}");
    let port: u16 = port.unwrap().parse().unwrap();
    assert_eq!(Feed::open(port, null_mut(), 0).unwrap().port, port);
}
