from geomdl import BSpline, fitting, operations
import numpy as np
import matplotlib.pyplot as plt
import time
import math

def mouse_wheel_zoom(canvas, ax):
    """Enable zooming with the mouse wheel."""
    def zoom_function(event):
        # Ignore zoom if cursor is outside plot
        if event.xdata is None or event.ydata is None:
            return
            
        # Set zoom factor based on scroll direction
        zoom = 1.2 if event.button == 'down' else 1/1.2 if event.button == 'up' else 1
        
        # Get current axis limits
        xlim, ylim = ax.get_xlim(), ax.get_ylim()
        
        # Calculate position ratios
        x_ratio = (event.xdata - xlim[0]) / (xlim[1] - xlim[0])
        y_ratio = (event.ydata - ylim[0]) / (ylim[1] - ylim[0])
        
        # Set new axis limits
        new_width = (xlim[1] - xlim[0]) * zoom
        new_height = (ylim[1] - ylim[0]) * zoom
        ax.set_xlim([event.xdata - x_ratio * new_width, event.xdata + (1-x_ratio) * new_width])
        ax.set_ylim([event.ydata - y_ratio * new_height, event.ydata + (1-y_ratio) * new_height])
        
        canvas.draw_idle()
        
    canvas.mpl_connect('scroll_event', zoom_function)

def load_airfoil_dat(filename):
    """
    Load airfoil data from a .dat file
    
    Parameters:
        filename (str): Path to the .dat file
        
    Returns:
        list: List of [x, y] coordinates
    """
    with open(filename, 'r') as f:
        # Skip the first line (header)
        next(f)
        # Read all data points
        points = []
        for line in f:
            try:
                values = line.strip().split()
                if len(values) == 2:
                    x, y = float(values[0]), float(values[1])
                    points.append([x, y])
            except ValueError:
                continue
    return points

def plot(evalpts, ctrlpts, pts, number_of_control_points, degree):
    # Plot points together on the same graph
    fig = plt.figure(figsize=(10, 8), dpi=96)
    ax = fig.add_subplot(111)

    plt.plot(
        evalpts[:, 0],
        evalpts[:, 1],
        color="black",
        linestyle="-",
        )
    plt.plot(
        ctrlpts[:, 0],
        ctrlpts[:, 1],
        color="grey",
        alpha=0.5,
        linestyle="--",
        marker="o",
        markersize=5
        )
    plt.plot(
        pts[:, 0],
        pts[:, 1],
        linestyle="",
        color="red",
        marker="o",
        markersize=2
        )
    
    plt.title(f"Number of Control Points = {number_of_control_points}, Degree = {degree}")
    plt.axis('equal')
    plt.tight_layout()
    
    # Apply mouse wheel zoom functionality
    mouse_wheel_zoom(fig.canvas, ax)
    
    plt.show()

def plot_dist(points, evalpts, ctrlpts, pts, number_of_control_points, degree, point_to_curve_distances, sample_size):
    # Plot points together on the same graph
    fig = plt.figure(figsize=(10, 8), dpi=96)
    ax = fig.add_subplot(111)

    plt.plot(
        evalpts[:, 0],
        evalpts[:, 1],
        color="black",
        linestyle="-",
        )
    plt.plot(
        ctrlpts[:, 0],
        ctrlpts[:, 1],
        color="grey",
        alpha=0.5,
        linestyle="--",
        marker="o",
        markersize=5
        )
    plt.plot(
        pts[:, 0],
        pts[:, 1],
        linestyle="",
        color="red",
        marker="o",
        markersize=2
        )
    
    # Plot distance vectors
    for i, dist_info in enumerate(point_to_curve_distances):
        # Extract original point and distance vector
        original_point = points[i]
        closest_point = dist_info[2]
        
        # Draw a line from the original point to original point + vector
        plt.plot(
            [original_point[0], closest_point[0]],
            [original_point[1], closest_point[1]],
            color='blue', alpha=0.7, linewidth=1
        )
    
    plt.title(f"Number of Control Points = {number_of_control_points}, Degree = {degree}, Sample Size = {sample_size}")
    plt.axis('equal')
    plt.tight_layout()
    
    # Apply mouse wheel zoom functionality
    mouse_wheel_zoom(fig.canvas, ax)
    
    plt.show()


def main():
    points = load_airfoil_dat("PW 2019 3m.dat")
    # points = load_airfoil_dat("AG34.dat")
    # points = ((0, 0), (3, 4), (-1, 4), (-4, 0), (-4, -3))
    control_points = (
        [0.0, 0.0],
        [6.517583847045898, 6.766287326812744],
        [-4.994658470153809, 4.158315181732178],
        [-4.0, -3.0]
        )
    
    best_fit = (
        [1.0, 0.0],
        [0.9385011839391457, -0.0022787423105742606],
        [0.6490673918999138, 0.033607468847924316],
        [0.22794313119874582, 0.06488393675189222],
        [0.03818701348274577, 0.041867261523820525],
        [-0.03581993947611508, -0.023387722393763678],
        [0.3217210477364791, -0.0265044255083151],
        [0.6115718425073421, -0.015567233183303391],
        [0.912762049860192, -0.005270067735746],
        [1.0, 0.0],
    )

    knots = [0.0, 0.0, 0.0, 0.0, 0.15052706919411718, 0.3118087510207577, 0.46711890091313735, 0.523316403237668, 0.6811194475530173, 0.8430131818426216, 1.0, 1.0, 1.0, 1.0]

    best_fit_curve = BSpline.Curve()
    best_fit_curve.degree = 3
    best_fit_curve.ctrlpts = best_fit
    best_fit_curve.knotvector = knots
    best_fit_curve.delta = 0.0001
    best_fit_curve.evaluate()

    plot(
        np.array(best_fit_curve.evalpts),
        np.array(best_fit_curve.ctrlpts),
        np.array(points),
        best_fit_curve.ctrlpts_size,
        best_fit_curve.degree,
        )
    
    degree = 3
    interpol_curve = fitting.interpolate_curve(points, degree=degree)
    print(interpol_curve._control_points_size)
    point_to_curve_distances = operations.point_curve_distance_batch(obj=interpol_curve, points=points)
    rms_error = math.sqrt(sum(d[0]**2 for d in point_to_curve_distances) / len(points))
    print(f"RMS Error: {rms_error}")

    point_to_curve_distances = []    

    for number_of_control_points in range(max(4, degree+1), interpol_curve.ctrlpts_size):
            # degree = number_of_control_points - 1
            degree = degree

            # Do global curve approximation
            start_time = time.time()
            curve = fitting.approximate_curve_by_distance(
                points=points,
                degree=degree,
                ctrlpts_size=number_of_control_points,
                )
            end_time = time.time()
            duration = end_time - start_time
            # print(f"Time taken for {number_of_control_points} control points: {duration} seconds")

            point_to_curve_distances = operations.point_curve_distance_batch(obj=curve, points=points)
            rms_error = math.sqrt(sum(d[0]**2 for d in point_to_curve_distances) / len(points))

            # Prepare points
            curve.delta = 0.0001
            evalpts = np.array(curve.evalpts)
            ctrlpts = np.array(curve.ctrlpts)
            pts = np.array(points)
                        
            # Save to a file - using number of control points in filename 
            with open(f'curve_data_{number_of_control_points}.txt', 'w') as f:
                f.write(f"Number of control points: {number_of_control_points}\n")
                f.write(f"Degree: {degree}\n")
                f.write(f"Error: {rms_error}\n")
                f.write(f"Duration: {duration} seconds\n")
                f.write("Control points:\n")
                for point in curve.ctrlpts:
                    f.write(f"  {point}\n")
                f.write("Knots:\n")
                f.write(f"  {curve.knotvector}\n")
                if hasattr(curve, 'weights'):
                    f.write("Weights:\n")
                    f.write(f"  {curve.weights}\n")
            
            str = f"{number_of_control_points} {rms_error} {duration}"
            str.replace(".", ",")
            print(str)
            
            # Plot the curve
            # plot_dist(points, evalpts, ctrlpts, pts, number_of_control_points, degree, point_to_curve_distances, 250)

if __name__ == '__main__':
    main()