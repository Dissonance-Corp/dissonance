defmodule Dissonance.ImageOptimizerTest do
  use ExUnit.Case, async: true

  alias Dissonance.ImageOptimizer

  @moduletag :tmp_dir

  defp write_image(dir, name, width, height) do
    path = Path.join(dir, name)
    image = Image.new!(width, height, color: [200, 30, 30])
    Image.write!(image, path)
    path
  end

  test "optimizable?/1 only accepts JPEG, PNG and WebP" do
    assert ImageOptimizer.optimizable?("image/jpeg")
    assert ImageOptimizer.optimizable?("image/png")
    assert ImageOptimizer.optimizable?("image/webp")
    refute ImageOptimizer.optimizable?("image/gif")
    refute ImageOptimizer.optimizable?("image/svg+xml")
    refute ImageOptimizer.optimizable?("application/pdf")
  end

  test "scales a big picture down to 2048px and re-encodes it as WebP", %{tmp_dir: dir} do
    path = write_image(dir, "big.png", 3000, 2000)

    assert {:ok, opt} = ImageOptimizer.optimize(path, File.stat!(path).size)
    assert opt.content_type == "image/webp"
    assert opt.width == 2048
    assert opt.height in 1364..1366
    assert <<"RIFF", _::binary-size(4), "WEBP", _::binary>> = opt.binary
  end

  test "never scales a picture up", %{tmp_dir: dir} do
    path = write_image(dir, "small.png", 64, 48)

    case ImageOptimizer.optimize(path, File.stat!(path).size) do
      {:ok, opt} -> assert {opt.width, opt.height} == {64, 48}
      {:keep, dims} -> assert {dims.width, dims.height} == {64, 48}
    end
  end

  # A noisy JPEG at low quality: the WebP would not save 10%, so it used to be kept as sent,
  # with the place it was taken.
  test "a photo with metadata is never kept as sent, even when the WebP is not smaller", %{
    tmp_dir: dir
  } do
    alias Vix.Vips.{MutableImage, Operation}

    {:ok, noise} = Operation.gaussnoise(512, 512, mean: 128.0, sigma: 60.0)
    {:ok, noise} = Operation.cast(noise, :VIPS_FORMAT_UCHAR)
    {:ok, rgb} = Operation.bandjoin([noise, noise, noise])

    xmp =
      ~s(<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:exif="http://ns.adobe.com/exif/1.0/" exif:GPSLatitude="23,33.0S"/></rdf:RDF></x:xmpmeta>)

    {:ok, tagged} = Vix.Vips.Image.mutate(rgb, &MutableImage.set(&1, "xmp-data", :VipsBlob, xmp))

    path = Path.join(dir, "photo.jpg")
    :ok = Vix.Vips.Image.write_to_file(tagged, path <> "[Q=40]")
    size = File.stat!(path).size

    assert {:ok, opt} = ImageOptimizer.optimize(path, size)
    assert opt.content_type == "image/webp"
    refute opt.binary =~ "GPSLatitude"

    {:ok, stored} = Vix.Vips.Image.new_from_buffer(opt.binary)
    {:ok, fields} = Vix.Vips.Image.header_field_names(stored)
    assert Enum.filter(fields, &(&1 in ~w(exif-data xmp-data iptc-data))) == []

    # The same picture without metadata is still kept as sent.
    plain = Path.join(dir, "plain.jpg")
    :ok = Vix.Vips.Image.write_to_file(rgb, plain <> "[Q=40,strip]")
    assert {:keep, %{width: 512}} = ImageOptimizer.optimize(plain, File.stat!(plain).size)
  end

  test "rejects a file that is not an image", %{tmp_dir: dir} do
    path = Path.join(dir, "fake.png")
    File.write!(path, "this is not a picture")

    assert {:error, :invalid_image} = ImageOptimizer.optimize(path, File.stat!(path).size)
  end

  describe "worth_keeping?/3" do
    test "any saving counts when the picture was scaled down" do
      assert ImageOptimizer.worth_keeping?(1000, 999, true)
      refute ImageOptimizer.worth_keeping?(1000, 1000, true)
    end

    test "without scaling it needs at least 10% savings" do
      assert ImageOptimizer.worth_keeping?(1000, 900, false)
      refute ImageOptimizer.worth_keeping?(1000, 950, false)
    end

    test "an empty result is never kept" do
      refute ImageOptimizer.worth_keeping?(1000, 0, true)
    end
  end
end
