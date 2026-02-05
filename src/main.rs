#[allow(unused_imports)]
use std::net::TcpListener;
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpStream,
    thread,
};

fn http_parser(stream: &TcpStream) -> String {
    let mut buf_reader = BufReader::new(stream);
    let mut request_line = String::new();
    buf_reader.read_line(&mut request_line).unwrap();

    let path = request_line.split_whitespace().nth(1).unwrap_or("/");

    match path {
        "/" => "HTTP/1.1 200 OK\r\n\r\n".to_string(),
        _ if path.starts_with("/echo/") => {
            let content = path.strip_prefix("/echo/").unwrap();
            let content_length = content.len();
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n{}",
                content_length, content
            )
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
        }
        _ => "HTTP/1.1 404 Not Found\r\n\r\n".to_string(),
    }
}

//  TODO: Tommorrow morning, adding threads for simultaneously...

fn main() {
    let listener = TcpListener::bind("127.0.0.1:4221").unwrap();

    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                thread::spawn(move || {
                    let response = http_parser(&stream);

                    let mut stream = stream;
                    stream.write(response.as_bytes()).unwrap();
                });
            }
            Err(e) => {
                println!("error: {}", e);
            }
        }
    }
}
