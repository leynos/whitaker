## Sự che giấu mã chết bên trong các mô-đun hỗ trợ của kiểm thử tích hợp.

test_support_dead_code = `{ $lint }` che khuất mã chết trong mô-đun hỗ trợ của kiểm thử tích hợp `{ $file }`.
    .note = Cargo biên dịch từng kiểm thử tích hợp như một crate riêng, nên `dead_code` được xét cho từng kiểm thử nhập khẩu; việc che giấu này ẩn các hàm trợ giúp mà mọi bên nhập khẩu để lại không dùng, cũng như các hàm trợ giúp chỉ một bên nhập khẩu sử dụng.
    .note-dominating = Sự che giấu này nằm trên một mục gốc của harness kiểm thử và chi phối một mô-đun hỗ trợ, nên nó bao gồm cả các hàm trợ giúp mà mọi bên nhập khẩu có thể để lại không dùng.
    .help = Hãy gỡ bỏ sự che giấu và xử lý các cảnh báo mã chết do từng đích kiểm thử báo cáo; hãy chuyển các hàm trợ giúp của một đích đến cạnh kiểm thử sử dụng chúng.
