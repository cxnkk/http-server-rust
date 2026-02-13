use flate2::Compression;
use flate2::write::GzEncoder;
#[allow(unused_imports)]
use std::net::TcpListener;
use std::{
    fs::{self, File},
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    thread,
};

enum Method {
    Get,
    Post,
    NotFound,
}

impl Method {
    fn parse(method: &str) -> Self {
        match method {
            "GET" => Method::Get,
            "POST" => Method::Post,
            _ => Method::NotFound,
        }
    }
}

enum Header {
    UserAgent,
    AcceptEncoding,
    ContentLength,
    NotFound,
}

impl Header {
    fn parse(header: &str) -> Self {
        match header {
            "Accept-Encoding" => Header::AcceptEncoding,
            "User-Agent" => Header::UserAgent,
            "Content-Length" => Header::ContentLength,
            _ => Header::NotFound,
        }
    }
}

fn absolute_path(directory: String, request_target: &str) -> String {
    let filename = request_target.strip_prefix("/files").unwrap();

    let absolute_path = directory + filename;
    absolute_path
}

fn handle_connection(directory: String, stream: &TcpStream) -> Vec<u8> {
    let mut buf_reader = BufReader::new(stream);
    let mut http_request = Vec::new();

    loop {
        let mut line = String::new();
        let bytes_read = buf_reader.read_line(&mut line).unwrap();

        if bytes_read == 0 || line == "\r\n" {
            break;
        }
        http_request.push(line);
    }

    if http_request.is_empty() {
        return Vec::new();
    }

    let req_line = &http_request[0];
    let http_method = req_line.split_whitespace().nth(0).unwrap();
    let req_target = req_line.split_whitespace().nth(1).unwrap_or("/");

    let mut compression_scheme = String::new();
    let mut user_agent = String::new();
    let mut body_size = 0;

    for line in &http_request {
        if let Some((key, value)) = line.split_once(":") {
            match Header::parse(key) {
                Header::AcceptEncoding => compression_scheme.push_str(value.trim()),
                Header::UserAgent => user_agent.push_str(value.trim()),
                Header::ContentLength => {
                    if let Ok(size) = value.trim().parse::<usize>() {
                        body_size = size;
                    }
                }
                Header::NotFound => continue,
            }
        }
    }

    match req_target {
        "/" => "HTTP/1.1 200 OK\r\n\r\n".to_string().into_bytes(),
        _ if req_target.starts_with("/echo/") => {
            let multiple_comp_schemes: &Vec<&str> = &compression_scheme.split(",").collect();
            let mut result = String::new();

            for comp_scheme in multiple_comp_schemes {
                if comp_scheme.trim().contains("gzip") {
                    result = comp_scheme.to_string();
                }
            }

            if result.contains("gzip") {
                let req_body = req_target.strip_prefix("/echo/").unwrap();

                let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
                let _ = encoder.write_all(req_body.as_bytes());
                let compressed_bytes = encoder.finish().unwrap();

                let headers = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Encoding: {}\r\nContent-Length: {}\r\n\r\n",
                    result,
                    compressed_bytes.len(),
                );

                let mut response: Vec<u8> = Vec::new();
                response.extend_from_slice(headers.as_bytes());
                response.extend_from_slice(&compressed_bytes);
                response
            } else {
                let content = req_target.strip_prefix("/echo/").unwrap();

                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n{}",
                    content.len(),
                    content
                )
                .into_bytes()
            }
        }
        "/user-agent" => format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n{}",
            user_agent.len(),
            user_agent
        )
        .into_bytes(),
        _ if req_target.starts_with("/files/") => match Method::parse(http_method) {
            Method::Get => {
                let absolute_path = absolute_path(directory, req_target);

                if let Ok(file_content) = fs::read(absolute_path) {
                    let mut response = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\n\r\n",
                            file_content.len(),
                        ).into_bytes();
                    response.extend(file_content);
                    response
                } else {
                    "HTTP/1.1 404 Not Found\r\n\r\n".to_string().into_bytes()
                }
            }
            Method::Post => {
                let absolute_path = absolute_path(directory, req_target);
                let mut file = File::create(absolute_path).unwrap();
                let mut buffer: Vec<u8> = vec![0; body_size];

                if buf_reader.read_exact(&mut buffer).is_ok() {
                    let _ = file.write_all(&buffer);
                    "HTTP/1.1 201 Created\r\n\r\n".to_string().into_bytes()
                } else {
                    "HTTP/1.1 500 Internal Server Error\r\n\r\n"
                        .to_string()
                        .into_bytes()
                }
            }
            Method::NotFound => "HTTP/1.1 404 Not Found\r\n\r\n".to_string().into_bytes(),
        },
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
                    let response = handle_connection(cloned_file, &stream);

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
