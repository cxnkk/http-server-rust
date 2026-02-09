#[allow(unused_imports)]
use std::net::TcpListener;
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::TcpStream,
    path::Path,
    thread,
};

fn http_parser(directory: String, stream: &TcpStream) -> Vec<u8> {
    let mut buf_reader = BufReader::new(stream);
    let mut request_line = String::new();
    buf_reader.read_line(&mut request_line).unwrap();

    let request_target = request_line.split_whitespace().nth(1).unwrap_or("/");

    match request_target {
        "/" => "HTTP/1.1 200 OK\r\n\r\n".to_string().into_bytes(),
        _ if request_target.starts_with("/echo/") => {
            let content = request_target.strip_prefix("/echo/").unwrap();

            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n{}",
                content.len(),
                content
            )
            .into_bytes()
        }
        "/user-agent" => {
            let mut user_agent = String::new();

            loop {
                let mut line = String::new();
                buf_reader.read_line(&mut line).unwrap();

                if let Some(value) = line.strip_prefix("User-Agent: ") {
                    user_agent.push_str(value.trim());
                }

                if line == "\r\n" {
                    break;
                }
            }
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n{}",
                user_agent.len(),
                user_agent
            )
            .into_bytes()
        }
        _ if request_target.starts_with("/files/") => {
            let filename = request_target.strip_prefix("/files/").unwrap();

            if let Ok(file) = fs::read(Path::new(&directory).join(filename)) {
                let mut response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\n\r\n",
                    file.len(),
                ).into_bytes();
                response.extend(file);
                response
            } else {
                "HTTP/1.1 404 Not Found\r\n\r\n".to_string().into_bytes()
            }
        }
        _ => "HTTP/1.1 404 Not Found\r\n\r\n".to_string().into_bytes(),
    }
}

fn main() {
    let mut args = std::env::args();
    let mut file = String::new();

    while let Some(arg) = args.next() {
        if arg == "--directory" {
            let dir = args.next().unwrap();
            file = dir;
        }
    }

    let listener = TcpListener::bind("127.0.0.1:4221").unwrap();

    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let cloned_file = file.clone();
                thread::spawn(move || {
                    let response = http_parser(cloned_file, &stream);

                    let mut stream = stream;
                    stream.write(&response).unwrap();
                });
            }
            Err(e) => {
                println!("error: {}", e);
            }
        }
    }
}
